//! Purchases and player profiles, on shops small enough to work out by hand.

use serde_json::{Value, json};

use super::*;
use crate::model::Model;

/// Upgrades `a`, `b` and `c`. Each step pays `income`, then opens the shop.
fn shop(costs: [&[f64]; 3], income: f64, policies: Value) -> Value {
    let upgrade = |stat: &str, costs: &[f64]| {
        let values: Vec<usize> = (1..=costs.len()).collect();
        json!({ "currency": "coins", "costs": costs,
            "effects": [{ "stat": stat, "mode": "flat", "values": values }] })
    };
    json!({
        "schema_version": 1,
        "clock": { "step": 1, "max_steps": 10, "timeout_outcome": "x" },
        "params": { "income": { "value": income, "bounds": [0, 1000] } },
        "stats": { "sa": 0, "sb": 0, "sc": 0 },
        "state": { "coins": 0 },
        "derived": { "owned": "shop.a + shop.b + shop.c" },
        "shop": { "a": upgrade("sa", costs[0]), "b": upgrade("sb", costs[1]), "c": upgrade("sc", costs[2]) },
        "rules": [
            { "id": "earn", "do": [{ "op": "add", "target": "coins", "value": "income" }] },
            { "id": "buy", "do": [{ "op": "shop" }] }
        ],
        "policies": policies,
        "metrics": {
            "coins": { "agg": "last", "expr": "coins" },
            "lowest": { "agg": "min", "expr": "coins" }
        }
    })
}

fn parse(model: &Value) -> Model {
    Model::from_json(&model.to_string()).expect("valid model")
}

/// Purchases of run 0 as `(time, upgrade, level)`.
fn purchases(model: &Value) -> Vec<(u32, String, u32)> {
    let trace = inspect(&parse(model), 1, 0, None).expect("run succeeds");
    let bought = trace.events.into_iter().filter_map(|event| match event {
        Event::Purchase {
            t, upgrade, level, ..
        } => Some((t as u32, upgrade, level)),
        _ => None,
    });
    bought.collect()
}

fn names(model: &Value) -> String {
    let bought = purchases(model).into_iter();
    bought
        .map(|(t, name, level)| format!("{t}{name}{level}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn cheapest() -> Value {
    json!({ "p": { "buy": [{ "pick": "cheapest" }] } })
}

fn focus(goals: Value, save: bool) -> Value {
    json!({ "p": { "buy": [{ "pick": "focus", "goals": goals, "save": save }, { "pick": "cheapest" }] } })
}

#[test]
fn ties_go_to_the_upgrade_that_is_listed_first() {
    let model = shop([&[5.0, 5.0], &[5.0], &[4.0]], 5.0, cheapest());
    // One coin is left after `c`, then a, a and b cost the same.
    assert_eq!(names(&model), "1c1 2a1 3a2 4b1");
}

#[test]
fn exact_money_is_enough_and_the_last_tier_is_the_last() {
    let model = shop([&[10.0, 20.0], &[30.0], &[40.0]], 100.0, cheapest());
    assert_eq!(names(&model), "1a1 1a2 1b1 1c1");
    let trace = inspect(&parse(&model), 1, 0, None).unwrap();
    assert_eq!(trace.metrics["lowest"], 0.0);
    // Nothing is bought after that: nine more steps of income are kept.
    assert_eq!(trace.metrics["coins"], 900.0);
    let levels: Vec<u32> = trace.upgrades.values().copied().collect();
    assert_eq!(levels, [2, 1, 1]);
}

#[test]
fn a_coin_short_is_not_enough() {
    let model = shop([&[10.0], &[10.0], &[10.0]], 9.0, cheapest());
    assert_eq!(names(&model), "2a1 3b1 4c1");
}

#[test]
fn effects_hold_the_total_of_each_tier() {
    let mut model = shop([&[1.0, 1.0, 1.0], &[1.0], &[1.0]], 1.0, cheapest());
    model["stats"]["sa"] = json!(100);
    model["shop"]["a"]["effects"] = json!([
        { "stat": "sa", "mode": "flat", "values": [10, 30, 60] },
        { "stat": "sa", "mode": "percent", "values": [0.5, 1, 2] },
        { "stat": "sa", "mode": "multiply", "values": [2, 3, 4] }
    ]);
    let trace = inspect(&parse(&model), 1, 0, None).unwrap();
    let column = trace.samples.columns.iter().position(|c| c == "sa");
    let values = trace.samples.rows.iter().map(|row| row[column.unwrap()]);
    let first: Vec<f64> = values.take(4).collect();
    // (100 + 10) * 1.5 * 2, (100 + 30) * 2 * 3, (100 + 60) * 3 * 4.
    assert_eq!(first, [330.0, 780.0, 1920.0, 1920.0]);
}

#[test]
fn levels_and_derived_values_are_up_to_date_for_the_next_rule() {
    let mut model = shop([&[1.0], &[1.0], &[1.0]], 3.0, cheapest());
    model["state"]["seen"] = json!(0);
    model["rules"].as_array_mut().unwrap().push(json!(
        { "id": "see", "when": "t == 1", "do": [{ "op": "set", "target": "seen", "value": "owned + 10 * sa" }] }
    ));
    model["metrics"] = json!({ "seen": { "agg": "last", "expr": "seen" } });
    let trace = inspect(&parse(&model), 1, 0, None).unwrap();
    assert_eq!(trace.metrics["seen"], 13.0);
}

#[test]
fn a_saver_waits_and_a_spender_buys_something_else() {
    let costs: [&[f64]; 3] = [&[10.0], &[4.0], &[3.0]];
    let goals = json!([{ "upgrade": "a", "level": "max" }]);
    let saver = shop(costs, 4.0, focus(goals.clone(), true));
    assert_eq!(names(&saver), "3a1 4c1 5b1");
    // 4 - 3 = 1, 5 - 4 = 1, then 5, 9 and 13 coins.
    let spender = shop(costs, 4.0, focus(goals, false));
    assert_eq!(names(&spender), "1c1 2b1 5a1");
}

#[test]
fn stages_follow_each_other_within_one_visit() {
    let goals = json!([
        { "upgrade": "c", "level": 1 },
        { "upgrade": "b", "level": "max" },
        { "upgrade": "c", "level": 2 }
    ]);
    let model = shop(
        [&[1.0, 1.0], &[2.0, 2.0], &[3.0, 3.0, 3.0]],
        15.0,
        focus(goals, true),
    );
    assert_eq!(names(&model), "1c1 1b1 1b2 1c2 1a1 1a2 1c3");
}

#[test]
fn until_and_limits_end_a_stage() {
    let model = |stage: Value| {
        let policies = json!({ "p": { "buy": [stage, { "pick": "focus", "goals": [{ "upgrade": "c", "level": 1 }] }] } });
        shop([&[1.0, 1.0, 1.0], &[2.0], &[9.0]], 100.0, policies)
    };
    let until = json!({ "pick": "cheapest", "until": [{ "upgrade": "a", "level": 2 }] });
    assert_eq!(names(&model(until)), "1a1 1a2 1c1");
    // Without a goal, the stage ends when its limits leave nothing to buy. After
    // the last stage, the player keeps the money.
    let limits = json!({ "pick": "cheapest", "limits": { "a": 1, "c": 0 } });
    assert_eq!(names(&model(limits)), "1a1 1b1 1c1");
}

#[test]
fn a_mix_follows_its_weights() {
    // One purchase per run: `a` has 3 of 6, and b and c share the other 3.
    let mix = json!({ "p": { "buy": [{ "pick": "mix", "weights": { "a": 3 }, "others": 3 }] } });
    let mut model = shop([&[1.0], &[1.0], &[1.0]], 1.0, mix);
    model["clock"]["max_steps"] = json!(1);
    model["metrics"] = json!({ "a": { "agg": "last", "expr": "shop.a" }, "b": { "agg": "last", "expr": "shop.b" } });
    let settings = Settings {
        runs: 20_000,
        ..Settings::default()
    };
    let batch = simulate(&parse(&model), &settings, &Limits::default()).unwrap();
    let share = |metric| batch.metric(metric).sum::<f64>() / 20_000.0;
    assert!((share(0) - 0.5).abs() < 0.015, "{}", share(0));
    assert!((share(1) - 0.25).abs() < 0.015, "{}", share(1));
}

#[test]
fn a_saving_mix_keeps_its_wish_and_a_spending_one_does_not() {
    // `a` takes four steps to save for. Drawing again each step would favour
    // the cheap `b`, so a saver must remember what was drawn.
    let model = |save: bool| {
        let mix = json!({ "p": { "buy": [{ "pick": "mix", "weights": { "a": 1, "b": 1 }, "save": save }] } });
        let mut model = shop([&[4.0], &[1.0], &[1.0]], 1.0, mix);
        model["clock"]["max_steps"] = json!(4);
        model["metrics"] = json!({
            "a": { "agg": "last", "expr": "shop.a" }, "c": { "agg": "last", "expr": "shop.c" }
        });
        parse(&model)
    };
    let settings = Settings {
        runs: 10_000,
        ..Settings::default()
    };
    let shares = |save| {
        let batch = simulate(&model(save), &settings, &Limits::default()).unwrap();
        [0, 1].map(|i| batch.metric(i).sum::<f64>() / 10_000.0)
    };
    let [a, c] = shares(true);
    assert!((a - 0.5).abs() < 0.02, "{a}");
    assert_eq!(c, 0.0, "an upgrade without weight is never bought");
    // Only `b` is affordable in step 1, so `a` is out of reach by step 4.
    assert_eq!(shares(false), [0.0, 0.0]);
}

#[test]
fn a_random_policy_draws_only_from_what_it_can_pay_for() {
    let mut model = shop([&[1.0], &[1.0], &[50.0]], 1.0, json!({ "p": {} }));
    model["clock"]["max_steps"] = json!(1);
    model["metrics"] = json!({
        "a": { "agg": "last", "expr": "shop.a" }, "b": { "agg": "last", "expr": "shop.b" },
        "coins": { "agg": "min", "expr": "coins" }
    });
    let settings = Settings {
        runs: 10_000,
        ..Settings::default()
    };
    let batch = simulate(&parse(&model), &settings, &Limits::default()).unwrap();
    let mean = |metric| batch.metric(metric).sum::<f64>() / 10_000.0;
    // Every run buys one of the two; the expensive one never blocks a draw.
    assert!((mean(0) - 0.5).abs() < 0.02 && mean(0) + mean(1) == 1.0);
    assert_eq!(mean(2), 0.0);
}

#[test]
fn a_greedy_policy_buys_only_what_raises_its_goal() {
    let costs: [&[f64]; 3] = [&[1.0, 1.0], &[1.0], &[1.0]];
    let greedy = |goal: &str| shop(costs, 10.0, json!({ "p": { "maximize": goal } }));
    // `a` adds nothing, so it is left alone and the money is kept.
    assert_eq!(names(&greedy("sb + 2 * sc")), "1c1 1b1");
    assert_eq!(names(&greedy("0 - sa")), "");
    // The price counts if the goal looks at the money.
    assert_eq!(names(&greedy("coins")), "");
    let trace = inspect(&parse(&greedy("0 - sa")), 1, 0, None).unwrap();
    assert_eq!(trace.metrics["coins"], 100.0);
}

#[test]
fn currencies_are_separate_purses() {
    let buys = |save: bool| {
        let policy = json!({ "p": { "buy": [{ "pick": "cheapest", "save": save }] } });
        let mut model = shop([&[2.0], &[5.0], &[6.0]], 20.0, policy);
        model["state"]["gems"] = json!(1);
        model["shop"]["a"]["currency"] = json!("gems");
        names(&model)
    };
    assert_eq!(buys(false), "1b1 1c1");
    // A saver waits for the cheapest number, whatever the currency.
    assert_eq!(buys(true), "");
}

#[test]
fn a_profile_plays_with_its_own_params() {
    let policies = json!({
        "plain": { "buy": [{ "pick": "cheapest" }] },
        "rich": { "params": { "income": 1000 }, "buy": [{ "pick": "cheapest" }] }
    });
    let model = parse(&shop([&[10.0], &[10.0], &[10.0]], 1.0, policies));
    let coins = |policy: &str| {
        let trace = inspect(&model, 1, 0, Some(policy)).unwrap();
        (trace.metrics["coins"], trace.overrides.len())
    };
    assert_eq!((coins("plain"), coins("rich")), ((0.0, 0), (9970.0, 1)));
}

#[test]
fn shops_are_deterministic_and_leave_other_streams_alone() {
    let policies = json!({
        "mix": { "buy": [{ "pick": "mix", "weights": { "a": 1 }, "others": 1 }] },
        "cheapest": { "buy": [{ "pick": "cheapest" }] }
    });
    let mut model = shop([&[3.0, 5.0], &[2.0, 7.0], &[4.0]], 2.0, policies);
    model["state"]["luck"] = json!(0);
    model["rules"].as_array_mut().unwrap().push(json!(
        { "id": "roll", "chance": 0.5, "do": [{ "op": "add", "target": "luck", "value": 1 }] }
    ));
    model["metrics"]["luck"] = json!({ "agg": "last", "expr": "luck" });
    let model = parse(&model);
    let on = |threads: usize, policy: &str| {
        let settings = Settings {
            runs: 500,
            seed: 7,
            policy: Some(policy.into()),
        };
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        let run = || simulate(&model, &settings, &Limits::default()).unwrap();
        pool.build().unwrap().install(run)
    };
    let mix = on(1, "mix");
    assert_eq!(mix, on(4, "mix"));
    // The same luck for every kind of player, so profiles are compared in pairs.
    assert!(mix.metric(2).eq(on(2, "cheapest").metric(2)));
    assert!(!mix.metric(0).eq(on(2, "cheapest").metric(0)));
}

#[test]
fn the_time_of_the_last_tier_is_recorded() {
    let model = parse(&shop([&[2.0, 2.0], &[3.0], &[900.0]], 2.0, cheapest()));
    let batch = simulate(&model, &Settings::default(), &Limits::default()).unwrap();
    assert!(batch.maxed_at(0).all(|step| step == 2));
    assert!(batch.maxed_at(1).all(|step| step == 4));
    assert_eq!(
        (batch.maxed_at(1).count(), batch.maxed_at(2).count()),
        (5_000, 0)
    );
}
