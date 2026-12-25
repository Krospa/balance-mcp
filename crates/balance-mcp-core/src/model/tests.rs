use super::*;
use serde_json::{Value, json};

fn base() -> Value {
    json!({
        "schema_version": 1,
        "clock": { "step": 1, "max_steps": 10, "timeout_outcome": "win" },
        "params": { "power": { "value": 5, "bounds": [1, 10] } },
        "tables": { "wave": [{ "from": 0, "hp": 1 }, { "from": 5, "hp": 2 }] },
        "stats": { "damage": "power" },
        "state": { "gold": 0 },
        "derived": { "income": "damage * 2", "double": "income * 2" },
        "items": { "sword": { "weight": 1, "max_stacks": 2,
            "effects": [{ "stat": "damage", "mode": "flat", "value": 1 }] } },
        "rules": [
            { "id": "earn", "do": [{ "op": "add", "target": "gold", "value": "income" }] },
            { "id": "rich", "when": "gold > 1e6", "do": [{ "op": "end", "outcome": "rich" }] }
        ],
        "metrics": { "gold": { "agg": "last", "expr": "gold" } },
        "targets": [{ "id": "t1", "metric": "gold", "stat": "p50", "range": [0, null] }]
    })
}

/// Problems after replacing the value at `pointer` in a valid model.
fn problems(pointer: &str, value: Value) -> Vec<Issue> {
    let mut model = base();
    *model.pointer_mut(pointer).expect("pointer exists") = value;
    match Model::from_json(&model.to_string()) {
        Ok(_) => Vec::new(),
        Err(error) => error.issues,
    }
}

#[test]
fn the_base_model_is_valid() {
    let model = Model::from_json(&base().to_string()).unwrap();
    assert_eq!(model.outcomes().collect::<Vec<_>>(), ["win", "rich"]);
    assert_eq!(model.policies().collect::<Vec<_>>(), ["random"]);
}

#[test]
fn problems_are_located_and_explained() {
    let cases = [
        ("/clock/step", json!(0), "/clock/step", "above 0"),
        ("/clock/max_steps", json!(0), "/clock/max_steps", "from 1"),
        (
            "/params/power",
            json!({ "value": 11, "bounds": [1, 10] }),
            "/params/power",
            "outside its bounds",
        ),
        (
            "/params/power",
            json!({ "value": 5, "bounds": [10, 1] }),
            "/params/power",
            "reversed",
        ),
        (
            "/params/power",
            json!({ "value": 5, "bound": [1, 10] }),
            "/params/power/bound",
            "unknown field",
        ),
        (
            "/params",
            json!({ "min": 1, "power": 2 }),
            "/params/min",
            "reserved",
        ),
        (
            "/params",
            json!({ "gold": 1, "power": 2 }),
            "/state/gold",
            "already defined",
        ),
        (
            "/params",
            json!({ "a b": 1, "power": 2 }),
            "/params/a b",
            "not a valid ID",
        ),
        (
            "/tables/wave/0/from",
            json!(1),
            "/tables/wave/0/from",
            "start at 0",
        ),
        (
            "/tables/wave/1/from",
            json!(0),
            "/tables/wave/1/from",
            "later",
        ),
        (
            "/tables/wave/1",
            json!({ "from": 5 }),
            "/tables/wave/1",
            "same columns",
        ),
        (
            "/stats/damage",
            json!("gold"),
            "/stats/damage",
            "not available here",
        ),
        (
            "/derived/income",
            json!("double"),
            "/derived/income",
            "not available here",
        ),
        (
            "/derived/income",
            json!("damge"),
            "/derived/income",
            "did you mean 'damage'",
        ),
        (
            "/items/sword/weight",
            json!(-1),
            "/items/sword/weight",
            "negative",
        ),
        (
            "/items/sword/max_stacks",
            json!(0),
            "/items/sword/max_stacks",
            "from 1",
        ),
        (
            "/items/sword/effects/0/stat",
            json!("armor"),
            "/items/sword/effects/0/stat",
            "unknown stat",
        ),
        ("/rules/1/id", json!("earn"), "/rules/1/id", "used twice"),
        (
            "/rules/0/do/0/target",
            json!("income"),
            "/rules/0/do/0/target",
            "only 'state'",
        ),
        (
            "/rules/0/do/0/target",
            json!("golf"),
            "/rules/0/do/0/target",
            "did you mean 'gold'",
        ),
        (
            "/rules/0/do/0/value",
            json!("1 +"),
            "/rules/0/do/0/value",
            "end of expression",
        ),
        (
            "/targets/0/metric",
            json!("gol"),
            "/targets/0/metric",
            "did you mean 'gold'",
        ),
        (
            "/targets/0/stat",
            json!("p0"),
            "/targets/0/stat",
            "percentile",
        ),
        (
            "/targets/0/range",
            json!([null, null]),
            "/targets/0/range",
            "at least one",
        ),
        (
            "/targets/0/range",
            json!([2, 1]),
            "/targets/0/range",
            "reversed",
        ),
        (
            "/targets/0",
            json!({ "id": "x", "outcome": "lose", "range": [0, 1] }),
            "/targets/0/outcome",
            "unknown outcome",
        ),
        (
            "/targets/0",
            json!({ "id": "x", "range": [0, 1] }),
            "/targets/0",
            "needs 'outcome'",
        ),
        (
            "/schema_version",
            json!(2),
            "/schema_version",
            "unsupported",
        ),
    ];
    for (at, value, pointer, message) in cases {
        let found = problems(at, value.clone());
        assert!(
            found
                .iter()
                .any(|i| i.pointer == pointer && i.message.contains(message)),
            "{at} = {value}: expected {pointer} '{message}', got {found:?}"
        );
    }
}

#[test]
fn every_problem_is_listed_at_once() {
    let mut model = base();
    model["clock"]["step"] = json!(-1);
    model["rules"][0]["do"][0]["value"] = json!("nope");
    model["targets"][0]["metric"] = json!("nope");
    let error = Model::from_json(&model.to_string()).unwrap_err();
    assert_eq!(error.issues.len(), 3, "{error}");
}

#[test]
fn bad_files_are_errors_not_panics() {
    for text in [
        "",
        "[]",
        "null",
        "{",
        "{}",
        r#"{"schema_version": "1"}"#,
        r#"{"schema_version": 1}"#,
    ] {
        assert!(Model::from_json(text).is_err(), "{text}");
    }
    let mut model = base();
    model["rules"][0]["do"][0] = json!({ "op": "add", "target": "gold", "value": 1, "extra": 1 });
    assert!(Model::from_json(&model.to_string()).is_err());
}

#[test]
fn the_hash_ignores_whitespace_but_not_content() {
    let compact = Model::from_json(&base().to_string()).unwrap();
    let pretty = Model::from_json(&serde_json::to_string_pretty(&base()).unwrap()).unwrap();
    assert_eq!(compact.hash(), pretty.hash());
    let mut changed = base();
    changed["params"]["power"]["value"] = json!(6);
    let changed = Model::from_json(&changed.to_string()).unwrap();
    assert_ne!(compact.hash(), changed.hash());
}

/// Problems after replacing the value at `pointer` in a valid model with a shop.
fn shop_problems(pointer: &str, value: Value) -> Vec<Issue> {
    let mut model = base();
    model["shop"] = json!({
        "blade": { "currency": "gold", "costs": [1, 2, 3],
            "effects": [{ "stat": "damage", "mode": "flat", "values": [1, 2, 3] }] },
        "charm": { "currency": "gold", "costs": [5] }
    });
    model["rules"][1]["do"] = json!([{ "op": "shop" }]);
    model["policies"] = json!({ "p": {
        "params": { "power": 10 },
        "buy": [
            { "pick": "mix", "weights": { "blade": 1 }, "until": [{ "upgrade": "blade", "level": 2 }] },
            { "pick": "focus", "goals": [{ "upgrade": "charm", "level": "max" }], "limits": { "blade": 2 } },
            { "pick": "cheapest" }
        ]
    } });
    if !pointer.is_empty() {
        *model.pointer_mut(pointer).expect("pointer exists") = value;
    }
    match Model::from_json(&model.to_string()) {
        Ok(_) => Vec::new(),
        Err(error) => error.issues,
    }
}

#[test]
fn shop_and_profile_problems_are_located_and_explained() {
    assert_eq!(shop_problems("", Value::Null), []);
    let stage = "/policies/p/buy/0";
    let cases = [
        (
            "/shop/blade/currency",
            json!("golf"),
            "",
            "did you mean 'gold'",
        ),
        ("/shop/blade/currency", json!("power"), "", "only 'state'"),
        ("/shop/blade/costs/1", json!(-2), "", "negative"),
        (
            "/shop/blade/costs/1",
            json!({ "value": 9, "bounds": [1, 2] }),
            "",
            "outside its bounds",
        ),
        ("/shop/charm/costs", json!([]), "", "one per tier"),
        (
            "/shop/blade/effects/0/values",
            json!([1]),
            "",
            "1 values for 3 costs",
        ),
        (
            "/shop/blade/effects/0/stat",
            json!("damag"),
            "",
            "did you mean 'damage'",
        ),
        (
            "/shop",
            json!({}),
            "/rules/1/do/0",
            "at least one entry in 'shop'",
        ),
        (
            "/stats/damage",
            json!("shop.blade"),
            "",
            "not available here",
        ),
        (
            "/derived/income",
            json!("shop.blad"),
            "",
            "did you mean 'shop.blade'",
        ),
        (
            "/policies/p/params/power",
            json!(11),
            "",
            "outside the bounds [1, 10]",
        ),
        (
            "/policies/p/params",
            json!({ "powr": 1 }),
            "/policies/p/params/powr",
            "did you mean 'power'",
        ),
        ("/policies/p/buy", json!([]), "", "at least one stage"),
        (stage, json!({ "pick": "dearest" }), "", "unknown variant"),
        (
            stage,
            json!({ "pick": "focus", "goals": [] }),
            "/policies/p/buy/0/goals",
            "at least one goal",
        ),
        (
            stage,
            json!({ "pick": "mix", "weights": {} }),
            "",
            "above 0",
        ),
        (
            stage,
            json!({ "pick": "mix", "weights": { "blade": -1 }, "others": 5 }),
            "/policies/p/buy/0/weights/blade",
            "negative",
        ),
        (
            stage,
            json!({ "pick": "mix", "weights": { "blade": 1 }, "until": [{ "upgrade": "charm", "level": 1 }] }),
            "/policies/p/buy/0/until/0",
            "never reached",
        ),
        (
            "/policies/p/buy/0/until/0/upgrade",
            json!("blad"),
            "",
            "did you mean 'blade'",
        ),
        (
            "/policies/p/buy/0/until/0/level",
            json!(4),
            "",
            "from 1 to 3",
        ),
        (
            "/policies/p/buy/0/until/0/level",
            json!("most"),
            stage,
            "or \"max\"",
        ),
        (
            "/policies/p/buy/1/goals/0",
            json!({ "upgrade": "blade", "level": 3 }),
            "/policies/p/buy/1/goals/0/level",
            "limit of 2",
        ),
        (
            "/policies/p/buy/1/limits/blade",
            json!(4),
            "",
            "only 3 tiers",
        ),
        (
            "/policies/p/buy/1/limits",
            json!({ "bade": 1 }),
            "/policies/p/buy/1/limits/bade",
            "did you mean 'blade'",
        ),
    ];
    for (at, value, pointer, message) in cases {
        let found = shop_problems(at, value.clone());
        let pointer = if pointer.is_empty() { at } else { pointer };
        assert!(
            found
                .iter()
                .any(|i| i.pointer.starts_with(pointer) && i.message.contains(message)),
            "{at} = {value}: expected {pointer} '{message}', got {found:?}"
        );
    }
    let mut model = base();
    model["tables"]["shop"] = json!([{ "from": 0, "x": 1 }]);
    assert!(
        Model::from_json(&model.to_string()).is_ok(),
        "only a problem with a shop"
    );
    model["shop"] = json!({ "blade": { "currency": "gold", "costs": [1] } });
    let error = Model::from_json(&model.to_string()).unwrap_err();
    assert!(error.to_string().contains("rename this table"));
}

#[test]
fn a_shop_that_no_rule_opens_is_valid_but_suspicious() {
    let mut model = base();
    let warnings = |model: &Value| Model::from_json(&model.to_string()).unwrap().warnings();
    assert_eq!(warnings(&model), []);
    model["shop"] = json!({ "blade": { "currency": "gold", "costs": [1] } });
    let [warning] = &warnings(&model)[..] else {
        panic!("one warning expected")
    };
    assert_eq!(warning.pointer, "/shop");
    assert!(warning.message.contains("no rule opens the shop"));
    let spend = json!({ "id": "spend", "do": [{ "op": "shop" }] });
    model["rules"].as_array_mut().unwrap().push(spend);
    assert_eq!(warnings(&model), []);
}
