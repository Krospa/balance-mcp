//! Item impact, policy comparison, sensitivity and patch search on models whose
//! answers can be worked out by hand.

#![allow(clippy::unwrap_used)]

use balance_mcp_core::{
    AnalysisError, Change, Comparison, FixedParam, Limits, Model, Report, Settings, Suggestions,
    Verdict, compare_policies, file_schema, item_impact, patch, sensitivity, suggest_patch,
};
use serde_json::{Value, json};

fn settings(runs: usize) -> Settings {
    Settings {
        runs,
        ..Settings::default()
    }
}

/// One step, one metric `m`, plus whatever `extra` adds.
fn text(extra: Value) -> String {
    let mut model = json!({
        "schema_version": 1,
        "clock": { "step": 1, "max_steps": 1, "timeout_outcome": "x" },
        "rules": []
    });
    let extra = extra.as_object().unwrap().clone();
    model.as_object_mut().unwrap().extend(extra);
    model.to_string()
}

/// A run takes one of two items: `strong` adds 2 to the score and `weak` 1.
fn shop(targets: &Value) -> Model {
    let item = |value| json!({ "weight": 1, "max_stacks": 1, "effects": [{ "stat": "score", "mode": "flat", "value": value }] });
    let text = text(json!({
        "stats": { "score": 0 },
        "items": { "weak": item(1), "strong": item(2) },
        "rules": [{ "id": "shop", "do": [{ "op": "offer", "count": 2 }] }],
        "policies": { "random": {}, "best": { "maximize": "score" }, "worst": { "maximize": "-score" } },
        "metrics": { "m": { "agg": "last", "expr": "score" } },
        "targets": targets
    }));
    Model::from_json(&text).unwrap()
}

#[test]
fn item_impact_is_the_gain_over_the_alternative() {
    let model = shop(&json!([]));
    let impacts = item_impact(&model, None, &settings(4_000), &Limits::default()).unwrap();
    assert_eq!(impacts.measure, "mean m");
    let [strong, weak] = &impacts.items[..] else {
        panic!("{impacts:?}")
    };
    // Half of the runs take each, and a ban sends them to the other one.
    assert_eq!(
        (strong.item.as_str(), weak.item.as_str()),
        ("strong", "weak")
    );
    assert!((strong.taken - 0.5).abs() < 0.03, "{strong:?}");
    assert!(strong.ci95[0] < 0.5 && 0.5 < strong.ci95[1], "{strong:?}");
    assert!(weak.ci95[0] < -0.5 && -0.5 < weak.ci95[1], "{weak:?}");
}

#[test]
fn an_item_target_is_judged_by_its_worst_item() {
    let verdict = |range: Value| {
        let model = shop(&json!([{ "id": "fair", "item_impact": "m", "range": range }]));
        let report = Report::run(&model, &settings(2_000), &Limits::default()).unwrap();
        let target = report.targets[0].clone();
        (target.verdict, target.item)
    };
    assert_eq!(verdict(json!([-1, 1])).0, Verdict::Pass);
    assert_eq!(
        verdict(json!([null, 0.2])),
        (Verdict::Fail, Some("strong".into()))
    );
    assert_eq!(
        verdict(json!([-0.2, null])),
        (Verdict::Fail, Some("weak".into()))
    );
}

#[test]
fn policies_are_compared_side_by_side() {
    let table = compare_policies(&shop(&json!([])), 1_000, 42, &Limits::default()).unwrap();
    let mean = |policy: &str| table.policies[policy].metrics["m"];
    assert_eq!((mean("best"), mean("worst")), (2.0, 1.0));
    assert!((mean("random") - 1.5).abs() < 0.1);
}

/// `m` is `10 * big + small`, without any chance.
fn sum(big: &Value, small: &Value, range: Value) -> String {
    text(json!({
        "params": { "big": big, "small": small },
        "metrics": { "m": { "agg": "last", "expr": "10 * big + small" } },
        "targets": [{ "id": "goal", "metric": "m", "stat": "mean", "range": range }]
    }))
}

fn tunable(value: f64) -> Value {
    json!({ "value": value, "bounds": [0, 2] })
}

#[test]
fn sensitivity_ranks_by_effect() {
    let text = sum(&tunable(1.0), &tunable(1.0), json!([20, null]));
    let run = |only: &[String]| sensitivity(&text, None, only, &settings(100), &Limits::default());
    let result = run(&[]).unwrap();
    assert_eq!(result.target, "goal");
    let found: Vec<_> = result
        .influences
        .iter()
        .map(|i| (i.path.as_str(), i.change))
        .collect();
    // 5% of the bounds' width to each side: from 0.9 to 1.1.
    assert_eq!(
        found,
        [("/params/big", Some(2.0)), ("/params/small", Some(0.2))]
    );
    assert_eq!(run(&["/params/small".into()]).unwrap().influences.len(), 1);
    // A path covers what is below it, not names that merely start alike.
    assert!(matches!(
        run(&["/params/sma".into()]),
        Err(AnalysisError::Request(_))
    ));
}

fn suggest(text: &str, max_changes: usize) -> Result<Suggestions, AnalysisError> {
    suggest_patch(text, &[], max_changes, &settings(200), &Limits::default())
}

#[test]
fn the_smallest_patch_is_found() {
    // From 11 to 13: `big` can do it alone with 1.2, `small` cannot.
    let text = sum(&tunable(1.0), &tunable(1.0), json!([13, 15]));
    let result = suggest(&text, 2).unwrap();
    let [only] = &result.suggestions[..] else {
        panic!("{result:?}")
    };
    let change = &only.effect.changes[0];
    assert_eq!((change.path.as_str(), change.after), ("/params/big", 1.2));
    assert_eq!((only.size, only.effect.changes.len()), (0.1, 1));
    assert!(result.search_complete && result.closest.is_none());
}

#[test]
fn a_second_number_is_changed_only_if_needed() {
    let text = sum(&tunable(1.0), &tunable(0.0), json!([21, 22]));
    let one = suggest(&text, 1).unwrap();
    assert!(one.suggestions.is_empty());
    let closest = &one.closest.unwrap().effect;
    assert_eq!(
        (closest.changes[0].path.as_str(), closest.changes[0].after),
        ("/params/big", 2.0)
    );
    let two = suggest(&text, 2).unwrap();
    assert_eq!(two.suggestions[0].effect.changes.len(), 2);
    assert_eq!(two.suggestions[0].effect.verdict_after, Some(Verdict::Pass));
}

#[test]
fn a_suggestion_holds_on_other_seeds() {
    let text = text(json!({
        "params": { "chance": { "value": 0.1, "bounds": [0, 1] } },
        "rules": [{ "id": "roll", "chance": "chance", "do": [{ "op": "end", "outcome": "hit" }] }],
        "targets": [{ "id": "hits", "outcome": "hit", "range": [0.3, 0.4] }]
    }));
    let result = suggest_patch(&text, &[], 1, &settings(2_000), &Limits::default()).unwrap();
    let after = result.suggestions[0].effect.changes[0].after;
    // Close to the edge, with a margin for the interval at 8,000 runs.
    assert!((0.305..0.33).contains(&after), "{after}");
    let fixed = text.replace("\"value\":0.1", &format!("\"value\":{after}"));
    assert_ne!(fixed, text);
    let fixed = Model::from_json(&fixed).unwrap();
    for seed in 1..5 {
        let settings = Settings {
            seed,
            ..settings(50_000)
        };
        let report = Report::run(&fixed, &settings, &Limits::default()).unwrap();
        assert_eq!(report.verdict, Some(Verdict::Pass), "seed {seed}");
    }
}

#[test]
fn a_search_without_a_goal_or_room_is_refused() {
    let met = suggest(&sum(&tunable(1.0), &tunable(1.0), json!([10, 12])), 2).unwrap();
    assert_eq!(
        (met.verdict, met.suggestions.len()),
        (Some(Verdict::Pass), 0)
    );
    let message = |text: &str| suggest(text, 2).unwrap_err().to_string();
    assert!(message(&text(json!({}))).contains("no targets"));
    let locked = json!({ "value": 1, "bounds": [0, 2], "locked": true });
    message(&sum(&locked, &json!(1), json!([13, 15])));
}

/// Editors use the stored schema. To update it, run
/// `balance-mcp schema > schema/model.schema.json`.
#[test]
fn the_stored_schema_is_current() {
    let stored: Value =
        serde_json::from_str(include_str!("../../../schema/model.schema.json")).unwrap();
    assert_eq!(stored, file_schema());
}

/// `m` is `10 * big + small`. The second policy replaces `big`.
fn profiles(big: &Value) -> String {
    let mut model: Value = serde_json::from_str(&sum(big, &tunable(1.0), json!([13, 15]))).unwrap();
    model["policies"] = json!({ "plain": {}, "fixed": { "params": { "big": 1.5 } } });
    model.to_string()
}

fn as_policy(policy: &str) -> Settings {
    Settings {
        policy: Some(policy.into()),
        ..settings(200)
    }
}

#[test]
fn params_that_the_profile_replaces_are_listed_and_not_tried() {
    let text = profiles(&tunable(1.0));
    let limits = Limits::default();
    let ranked = |policy| sensitivity(&text, None, &[], &as_policy(policy), &limits).unwrap();
    let fixed = [FixedParam {
        path: "/params/big".into(),
        value: 1.5,
    }];
    let result = ranked("fixed");
    let paths: Vec<_> = result.influences.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        (paths, &result.fixed_by_profile[..]),
        (vec!["/params/small"], &fixed[..])
    );
    assert_eq!(result.value, Some(16.0));
    let plain = ranked("plain");
    assert_eq!(
        (plain.influences.len(), plain.fixed_by_profile.len()),
        (2, 0)
    );

    let found = suggest_patch(&text, &[], 2, &as_policy("fixed"), &limits).unwrap();
    assert_eq!(found.fixed_by_profile, fixed);
    // From 16 to 15 with `small` alone.
    let changes = &found.suggestions[0].effect.changes;
    assert_eq!(
        (changes.len(), changes[0].path.as_str(), changes[0].after),
        (1, "/params/small", 0.0)
    );

    let only = ["/params/big".to_owned()];
    let error = sensitivity(&text, None, &only, &as_policy("fixed"), &limits).unwrap_err();
    assert!(
        error.to_string().contains("fixed by profile 'fixed'"),
        "{error}"
    );
}

#[test]
fn a_patch_to_a_replaced_param_says_whom_it_misses() {
    let change = Change {
        path: "/params/big".into(),
        value: 2.0,
    };
    let patched = patch(&profiles(&tunable(1.0)), &[change]).unwrap();
    let limits = Limits::default();
    let effect = |policy| Comparison::new(&patched, &as_policy(policy), &limits).unwrap();
    let (plain, fixed) = (effect("plain"), effect("fixed"));
    assert_eq!(
        (plain.metrics["m"].change, fixed.metrics["m"].change),
        (10.0, 0.0)
    );
    // Reported under every policy, because the change is for all of them.
    assert_eq!(plain.fixed_by_profile["/params/big"], ["fixed"]);
    assert_eq!(fixed.overrides["big"], 1.5);

    let table = compare_policies(&patched.after, 200, 42, &limits).unwrap();
    assert!(table.policies["plain"].overrides.is_empty());
    assert_eq!(table.policies["fixed"].overrides["big"], 1.5);
}

#[test]
fn a_profile_may_replace_a_locked_or_plain_param() {
    let locked = json!({ "value": 1, "bounds": [0, 2], "locked": true });
    for big in [locked, json!(1)] {
        assert!(Model::from_json(&profiles(&big)).is_ok(), "{big}");
    }
}

#[test]
fn shop_numbers_are_patched_like_any_other() {
    let text = text(json!({
        "stats": { "s": 0 },
        "state": { "coins": 10 },
        "shop": { "blade": {
            "currency": "coins",
            "costs": [{ "value": 11, "bounds": [5, 20] }, { "value": 90, "bounds": [5, 99], "locked": true }],
            "effects": [{ "stat": "s", "mode": "flat", "values": [{ "value": 1, "bounds": [0, 9] }, 2] }]
        } },
        "rules": [{ "id": "buy", "do": [{ "op": "shop" }] }],
        "policies": { "p": { "buy": [{ "pick": "cheapest" }] } },
        "metrics": { "m": { "agg": "last", "expr": "s" } }
    }));
    let change = |path: &str, value| Change {
        path: path.into(),
        value,
    };
    let (cost, value) = ("/shop/blade/costs/0", "/shop/blade/effects/0/values/0");
    let patched = patch(&text, &[change(cost, 10.0), change(value, 7.0)]).unwrap();
    let result = Comparison::new(&patched, &settings(10), &Limits::default()).unwrap();
    assert_eq!(
        (result.metrics["m"].before, result.metrics["m"].after),
        (0.0, 7.0)
    );
    for (path, value, reason) in [
        (cost, 21.0, "outside the bounds"),
        ("/shop/blade/costs/1", 50.0, "locked"),
        ("/shop/blade/effects/0/values/1", 3.0, "not a tunable"),
    ] {
        let error = patch(&text, &[change(path, value)]).unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
    }
}

/// Buys tiers of one upgrade with 45 gold, unless `income` is raised. Two tiers are
/// not enough for the target.
fn tiers(costs: &Value, gold: f64, only: &str) -> Suggestions {
    let text = text(json!({
        "params": { "income": { "value": gold, "bounds": [0, 200] } },
        "state": { "gold": "income" },
        "shop": { "blade": { "currency": "gold", "costs": costs } },
        "rules": [{ "id": "spend", "do": [{ "op": "shop" }] }],
        "metrics": { "level": { "agg": "last", "expr": "shop.blade" } },
        "targets": [{ "id": "all", "metric": "level", "stat": "mean", "range": [2.5, 3.5] }]
    }));
    let only = [only.to_owned()];
    let limits = Limits::default();
    suggest_patch(&text, &only, 2, &settings(200), &limits).unwrap()
}

fn changed(suggestions: &Suggestions) -> Vec<(&str, f64)> {
    let all = suggestions.suggestions.iter();
    all.flat_map(|s| &s.effect.changes)
        .map(|c| (c.path.as_str(), c.after))
        .collect()
}

#[test]
fn a_suggestion_does_not_make_a_later_tier_cheaper() {
    let last = json!({ "value": 90, "bounds": [1, 100] });
    // Only 15 gold is left for the last tier, which is less than the second costs.
    let found = tiers(&json!([10, 20, last]), 45.0, "");
    assert_eq!(changed(&found), [("/params/income", 120.0)]);
    let found = tiers(&json!([10, 20, last]), 45.0, "/shop");
    assert_eq!(changed(&found), []);
    assert!(found.closest.is_none());
    // A price that is not tunable counts too, and so does one that is.
    let second = json!({ "value": 20, "bounds": [1, 100] });
    let found = tiers(&json!([10, second, last]), 45.0, "/shop/blade/costs/2");
    assert_eq!(changed(&found), []);
}

#[test]
fn tiers_may_cost_the_same() {
    let last = json!({ "value": 90, "bounds": [1, 100] });
    let found = tiers(&json!([10, 20, last]), 50.0, "/shop");
    assert_eq!(changed(&found), [("/shop/blade/costs/2", 20.0)]);
}

#[test]
fn prices_that_already_fall_may_fall_further() {
    let last = json!({ "value": 19, "bounds": [1, 100] });
    let found = tiers(&json!([10, 20, last]), 45.0, "/shop");
    assert_eq!(changed(&found), [("/shop/blade/costs/2", 15.0)]);
}
