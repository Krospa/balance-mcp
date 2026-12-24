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
