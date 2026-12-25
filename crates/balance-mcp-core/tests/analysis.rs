//! Run inspection and before/after comparison on the survivor sample.

#![allow(clippy::unwrap_used)]

use balance_mcp_core::{
    Change, Comparison, Event, Limits, Model, Report, Settings, Verdict, inspect, patch, simulate,
};

fn survivor() -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/survivor.json");
    std::fs::read_to_string(path).unwrap()
}

fn compare(changes: &[(&str, f64)]) -> Comparison {
    let changes: Vec<Change> = changes
        .iter()
        .map(|(path, value)| Change {
            path: (*path).into(),
            value: *value,
        })
        .collect();
    let patched = patch(&survivor(), &changes).unwrap();
    Comparison::new(&patched, &Settings::default(), &Limits::default()).unwrap()
}

#[test]
fn an_inspected_run_is_the_one_from_the_batch() {
    let model = Model::from_json(&survivor()).unwrap();
    for policy in ["random", "greedy_dps"] {
        let settings = Settings {
            runs: 50,
            seed: 9,
            policy: Some(policy.into()),
        };
        let batch = simulate(&model, &settings, &Limits::default()).unwrap();
        for run in [0, 17, 49] {
            let trace = inspect(&model, 9, run, Some(policy)).unwrap();
            let outcome = batch.outcomes[run as usize] as usize;
            assert_eq!(trace.outcome, model.outcomes().nth(outcome).unwrap());
            let peak = batch.metric(1).nth(run as usize).unwrap();
            assert_eq!(trace.metrics["peak_dps"], peak);
        }
    }
}

#[test]
fn a_trace_is_consistent() {
    let model = Model::from_json(&survivor()).unwrap();
    let report = Report::run(&model, &Settings::default(), &Limits::default()).unwrap();
    let winner = report.metrics["survival"].highest_runs[0];
    let trace = inspect(&model, 42, winner, None).unwrap();
    assert_eq!((trace.outcome.as_str(), trace.time), ("win", 900.0));
    let mut picks = 0;
    let mut rows = Vec::new();
    for event in &trace.events {
        match event {
            Event::Offer {
                options, picked, ..
            } => {
                assert!(options.contains(picked));
                picks += 1;
            }
            Event::Table { t, row, .. } => rows.push((*t, *row)),
            Event::Purchase { .. } => {}
        }
    }
    assert_eq!(picks, 900 / 45);
    assert_eq!(trace.items.values().sum::<u32>(), picks);
    // A row from 180 s covers the step that ends at 181 s.
    assert_eq!(rows, [(181.0, 1), (421.0, 2)]);
    let samples = &trace.samples;
    assert_eq!((samples.rows.len(), samples.rows[19][0]), (20, 900.0));
    assert!(
        samples
            .rows
            .iter()
            .all(|r| r.len() == samples.columns.len())
    );
}

#[test]
fn a_patch_that_fixes_the_sample_is_recognised() {
    let c = compare(&[
        ("/items/blast_radius/effects/0/value", 0.85),
        ("/items/regeneration/effects/0/value", 0.67),
    ]);
    assert_eq!(c.verdict_before, Some(Verdict::Fail));
    assert_eq!(c.verdict_after, Some(Verdict::Pass));
    let peak = &c.metrics["peak_dps"];
    assert!(peak.ci95[1] < 0.0, "{peak:?}");
    assert!(
        (peak.after - peak.before - peak.change).abs() < 0.02,
        "{peak:?}"
    );
}

#[test]
fn changing_nothing_shows_no_difference() {
    let c = compare(&[("/params/base_dps", 25.0)]);
    for d in c.outcomes.values().chain(c.metrics.values()) {
        assert_eq!((d.change, d.ci95), (0.0, [0.0, 0.0]));
    }
}

#[test]
fn outcome_changes_mirror_each_other() {
    let c = compare(&[("/params/contact", 0.018)]);
    let (win, loss) = (&c.outcomes["win"], &c.outcomes["loss"]);
    assert!(win.ci95[0] > 0.0, "{win:?}");
    assert_eq!(win.change, -loss.change);
}
