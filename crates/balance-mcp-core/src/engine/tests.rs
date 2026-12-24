use std::time::Duration;

use serde_json::{Value, json};

use super::*;
use crate::model::Model;

fn model(parts: Value) -> Model {
    let mut file = json!({
        "schema_version": 1,
        "clock": { "step": 1, "max_steps": 10, "timeout_outcome": "timeout" },
        "rules": []
    });
    for (key, value) in parts.as_object().expect("an object") {
        file[key] = value.clone();
    }
    Model::from_json(&file.to_string()).expect("valid model")
}

fn settings(runs: usize, seed: u64) -> Settings {
    Settings {
        runs,
        seed,
        policy: None,
    }
}

fn run(model: &Model, runs: usize, seed: u64) -> Batch {
    simulate(model, &settings(runs, seed), &Limits::default()).expect("simulation succeeds")
}

fn first_metric(parts: Value) -> f64 {
    let batch = run(&model(parts), 1, 1);
    batch.metric(0).next().expect("one run")
}

fn sample(name: &str) -> Model {
    let path = format!("{}/../../models/{name}.json", env!("CARGO_MANIFEST_DIR"));
    Model::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn stat_formula() {
    // (10 + 2 * 5) * (1 + 2 * 0.25) * 2 * 2, with two stacks of everything.
    let effect = |mode, value| json!({ "stat": "s", "mode": mode, "value": value });
    let value = first_metric(json!({
        "clock": { "step": 1, "max_steps": 2, "timeout_outcome": "x" },
        "stats": { "s": 10 },
        "items": { "all": { "weight": 1, "max_stacks": 2,
            "effects": [effect("multiply", 2.0), effect("flat", 5.0), effect("percent", 0.25)] } },
        "rules": [{ "id": "o", "do": [{ "op": "offer", "count": 3 }] }],
        "metrics": { "s": { "agg": "last", "expr": "s" } }
    }));
    assert_eq!(value, 120.0);
}

#[test]
fn stacks_never_exceed_the_maximum() {
    let value = first_metric(json!({
        "stats": { "s": 0 },
        "items": { "a": { "weight": 1, "max_stacks": 3,
            "effects": [{ "stat": "s", "mode": "flat", "value": 1 }] } },
        "rules": [{ "id": "o", "do": [{ "op": "offer", "count": 1 }] }],
        "metrics": { "s": { "agg": "last", "expr": "s" } }
    }));
    assert_eq!(value, 3.0);
}

#[test]
fn rules_run_in_order_and_refresh_derived_values() {
    let value = first_metric(json!({
        "clock": { "step": 1, "max_steps": 1, "timeout_outcome": "x" },
        "state": { "a": 1, "seen": 0 },
        "derived": { "twice": "a * 2", "four": "twice * 2" },
        "rules": [
            { "id": "one", "do": [{ "op": "set", "target": "a", "value": 5 }] },
            { "id": "two", "do": [{ "op": "set", "target": "seen", "value": "four" }] }
        ],
        "metrics": { "seen": { "agg": "last", "expr": "seen" } }
    }));
    assert_eq!(value, 20.0);
}

#[test]
fn every_counts_steps_and_time_uses_the_step_length() {
    let batch = run(
        &model(json!({
            "clock": { "step": 0.5, "max_steps": 10, "timeout_outcome": "x" },
            "state": { "n": 0 },
            "rules": [{ "id": "r", "every": 3, "do": [{ "op": "add", "target": "n", "value": 1 }] }],
            "metrics": {
                "n": { "agg": "last", "expr": "n" },
                "t": { "agg": "last", "expr": "t" },
                "sum": { "agg": "sum", "expr": "t" },
                "mean": { "agg": "mean", "expr": "t" },
                "min": { "agg": "min", "expr": "t" },
                "max": { "agg": "max", "expr": "0 - t" }
            }
        })),
        1,
        1,
    );
    let values: Vec<f64> = (0..6).filter_map(|i| batch.metric(i).next()).collect();
    assert_eq!(values, [3.0, 5.0, 27.5, 2.75, 0.5, -0.5]);
}

#[test]
fn table_rows_start_on_time() {
    // Steps cover [0, 0.1), [0.1, 0.2), ... so a row from 0.3 starts at step 4.
    let value = first_metric(json!({
        "clock": { "step": 0.1, "max_steps": 10, "timeout_outcome": "x" },
        "tables": { "w": [{ "from": 0, "v": 0 }, { "from": 0.3, "v": 1 }, { "from": 99, "v": 50 }] },
        "metrics": { "late": { "agg": "sum", "expr": "w.v" } }
    }));
    // In binary, 3 * 0.1 is just above 0.3, so step 4 is included.
    assert_eq!(value, 7.0);
}

#[test]
fn end_stops_the_run_and_the_rest_of_the_rule_list() {
    let batch = run(
        &model(json!({
            "state": { "x": 0 },
            "rules": [
                { "id": "stop", "when": "t == 4", "do": [{ "op": "end", "outcome": "done" }] },
                { "id": "count", "do": [{ "op": "add", "target": "x", "value": 1 }] }
            ],
            "metrics": { "x": { "agg": "last", "expr": "x" } }
        })),
        2,
        1,
    );
    assert_eq!(batch.ended_at, [Some(4), Some(4)]);
    assert_eq!(batch.metric(0).collect::<Vec<_>>(), [3.0, 3.0]);
}

#[test]
fn greedy_policy_picks_the_best_option_and_leaves_no_trace() {
    let item = |stat| {
        json!({ "weight": 1, "max_stacks": 1,
        "effects": [{ "stat": stat, "mode": "flat", "value": 1 }] })
    };
    let batch = run(
        &model(json!({
            "clock": { "step": 1, "max_steps": 1, "timeout_outcome": "x" },
            "stats": { "a": 0, "b": 0 },
            "derived": { "goal": "b * 10 + a" },
            "items": { "first": item("a"), "best": item("b"), "third": item("a") },
            "rules": [{ "id": "o", "do": [{ "op": "offer", "count": 3 }] }],
            "policies": { "greedy": { "maximize": "goal" } },
            "metrics": { "goal": { "agg": "last", "expr": "goal" } }
        })),
        200,
        1,
    );
    assert!(batch.metric(0).all(|v| v == 10.0));
}

#[test]
fn offers_follow_the_weights() {
    let item = |weight, value| {
        json!({ "weight": weight, "max_stacks": 1,
        "effects": [{ "stat": "s", "mode": "flat", "value": value }] })
    };
    let batch = run(
        &model(json!({
            "clock": { "step": 1, "max_steps": 1, "timeout_outcome": "x" },
            "stats": { "s": 0 },
            "items": { "common": item(3, 0), "rare": item(1, 1), "never": item(0, 1000) },
            "rules": [{ "id": "o", "do": [{ "op": "offer", "count": 1 }] }],
            "metrics": { "rare": { "agg": "last", "expr": "s" } }
        })),
        40_000,
        1,
    );
    let share = batch.metric(0).sum::<f64>() / 40_000.0;
    assert!((share - 0.25).abs() < 0.01, "{share}");
}

#[test]
fn results_do_not_depend_on_the_thread_count() {
    let model = sample("survivor");
    let on = |threads| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| run(&model, 500, 7))
    };
    let single = on(1);
    assert_eq!(single, on(3));
    assert_eq!(single, on(8));
}

#[test]
fn a_run_depends_only_on_seed_and_id() {
    let model = sample("survivor");
    let (short, long) = (run(&model, 100, 7), run(&model, 300, 7));
    assert_eq!(short.outcomes, long.outcomes[..100]);
    assert!(short.metric(1).eq(long.metric(1).take(100)));
}

#[test]
fn neighbouring_seeds_share_no_runs() {
    let model = sample("gacha");
    let (a, b) = (run(&model, 2_000, 42), run(&model, 2_000, 43));
    // With `seed + run_id`, run i + 1 of one batch would equal run i of the other.
    let shifted = a.ended_at[1..].iter().zip(&b.ended_at);
    let same = shifted.filter(|(x, y)| x == y).count();
    assert!(same < 300, "{same} of 1999 runs match");
}

#[test]
fn unrelated_rules_do_not_disturb_random_streams() {
    let drop = json!({ "id": "drop", "chance": 0.1, "do": [{ "op": "end", "outcome": "drop" }] });
    let noise =
        json!({ "id": "noise", "chance": 0.5, "do": [{ "op": "add", "target": "x", "value": 1 }] });
    let build = |rules: Value| model(json!({ "state": { "x": 0 }, "rules": rules }));
    let alone = run(&build(json!([drop])), 1_000, 1);
    let mixed = run(&build(json!([noise, drop])), 1_000, 1);
    assert_eq!(alone.ended_at, mixed.ended_at);
}

#[test]
fn faults_name_the_rule_step_and_first_run() {
    let model = model(json!({
        "state": { "x": 0 },
        "rules": [{ "id": "bad", "when": "1 / (t - 3) > 0",
            "do": [{ "op": "add", "target": "x", "value": 1 }] }]
    }));
    let error = simulate(&model, &settings(1_000, 9), &Limits::default()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "division by zero in /rules/0 ('bad') at step 3 of run 0 (seed 9)"
    );
}

#[test]
fn growth_to_infinity_is_a_fault() {
    let model = model(json!({
        "clock": { "step": 1, "max_steps": 5000, "timeout_outcome": "x" },
        "state": { "x": 1 },
        "rules": [{ "id": "grow", "do": [{ "op": "add", "target": "x", "value": "x" }] }]
    }));
    let error = simulate(&model, &settings(1, 1), &Limits::default()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("not a finite number in /rules/0")
    );
}

#[test]
fn limits_are_errors() {
    let model = sample("survivor");
    let limits = Limits {
        max_runs: 10,
        max_time: Duration::ZERO,
    };
    assert!(matches!(
        simulate(&model, &settings(11, 1), &limits),
        Err(SimError::Settings(_))
    ));
    assert!(matches!(
        simulate(&model, &settings(0, 1), &limits),
        Err(SimError::Settings(_))
    ));
    assert!(matches!(
        simulate(&model, &settings(10, 1), &limits),
        Err(SimError::TimeLimit { .. })
    ));
    let unknown = Settings {
        policy: Some("nope".into()),
        ..settings(1, 1)
    };
    let error = simulate(&model, &unknown, &Limits::default()).unwrap_err();
    assert!(error.to_string().contains("available: random, greedy_dps"));
}
