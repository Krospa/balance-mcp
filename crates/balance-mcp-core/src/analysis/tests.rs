use super::targets::judge;
use super::*;
use crate::engine::{Batch, Limits, Settings, simulate};
use crate::model::{Measure, Model, Quantity, Target};

/// A batch whose metric is 1, 2, ..., `runs` in a scrambled but fixed order.
fn counting(runs: usize) -> Batch {
    let model = Model::from_json(
        r#"{ "schema_version": 1,
             "clock": { "step": 1, "max_steps": 1, "timeout_outcome": "x" },
             "rules": [],
             "metrics": { "m": { "agg": "last", "expr": "0" } } }"#,
    )
    .unwrap();
    let settings = Settings {
        runs,
        ..Settings::default()
    };
    let mut batch = simulate(&model, &settings, &Limits::default()).unwrap();
    batch.set_metric_for_test(|run| ((run * 7919) % runs + 1) as f64);
    batch
}

fn target(measure: Measure, low: Option<f64>, high: Option<f64>) -> Target {
    Target {
        id: "t".into(),
        measure,
        low,
        high,
    }
}

#[test]
fn wilson_matches_published_values() {
    // Newcombe (1998), table I: 81/263 and 0/20.
    let i = wilson(81, 263);
    assert!(
        (i.low - 0.2553).abs() < 5e-5 && (i.high - 0.3662).abs() < 5e-5,
        "{i:?}"
    );
    let i = wilson(0, 20);
    assert!(i.low == 0.0 && (i.high - 0.1611).abs() < 5e-5, "{i:?}");
    assert_eq!(wilson(20, 20).high, 1.0);
}

#[test]
fn percentiles_and_mean() {
    let sorted = Sorted::new(&counting(1000), 0);
    assert_eq!(sorted.mean().estimate, 500.5);
    assert_eq!(sorted.percentile(10).estimate, 100.0);
    assert_eq!(sorted.percentile(50).estimate, 500.0);
    assert_eq!(sorted.percentile(99).estimate, 990.0);
    let p50 = sorted.percentile(50);
    assert!(p50.low > 460.0 && p50.low < 475.0 && p50.high > 525.0 && p50.high < 540.0);
}

#[test]
fn a_single_run_does_not_panic() {
    let batch = counting(1);
    let sorted = Sorted::new(&batch, 0);
    assert_eq!(sorted.percentile(99).estimate, 1.0);
    assert_eq!(sorted.extremes(3), (vec![0], vec![0]));
}

#[test]
fn extremes_are_run_ids() {
    let batch = counting(1000);
    let (low, high) = Sorted::new(&batch, 0).extremes(2);
    let value = |run: u64| batch.metric(0).nth(run as usize).unwrap();
    assert_eq!(low.into_iter().map(value).collect::<Vec<_>>(), [1.0, 2.0]);
    assert_eq!(
        high.into_iter().map(value).collect::<Vec<_>>(),
        [1000.0, 999.0]
    );
}

#[test]
fn verdicts() {
    let mean = Sorted::new(&counting(1000), 0).mean();
    let check = |low, high| {
        let t = target(Measure::Metric(0, Quantity::Mean), low, high);
        judge(&t, Some(mean), 1000)
    };
    // The mean is 500.5 with an interval of about ±18.
    assert_eq!(check(Some(400.0), Some(600.0)).verdict, Verdict::Pass);
    assert_eq!(check(None, Some(600.0)).verdict, Verdict::Pass);
    assert_eq!(check(Some(600.0), None).verdict, Verdict::Fail);
    assert_eq!(check(None, Some(400.0)).verdict, Verdict::Fail);
    let close = check(Some(490.0), None);
    assert_eq!(close.verdict, Verdict::Inconclusive);
    // (18 / 10.5)^2 * 1000 * 1.2 is about 3,500.
    let runs = close.suggested_runs.unwrap();
    assert!((3_000..4_500).contains(&runs), "{runs}");
    // Exactly on the limit, no number of runs is enough.
    assert_eq!(check(Some(500.5), None).suggested_runs, None);
}

#[test]
fn a_ratio_needs_positive_percentiles() {
    let mut batch = counting(1000);
    let ratio = |batch: &Batch| Sorted::new(batch, 0).ratio(90, 50);
    let i = ratio(&batch).unwrap();
    assert!(i.estimate == 1.8 && i.low < 1.8 && i.high > 1.8);
    batch.set_metric_for_test(|run| run as f64 - 600.0);
    assert_eq!(ratio(&batch), None);
}

#[test]
fn running_share_counts_runs_not_yet_ended() {
    let mut batch = counting(4);
    batch.ended_at = vec![Some(5), None, Some(10), None];
    assert_eq!(
        still_running(&batch, 20, 4),
        [(5, 0.75), (10, 0.5), (15, 0.5), (20, 0.5)]
    );
    batch.ended_at = vec![Some(1), Some(2), Some(2), Some(2)];
    assert_eq!(still_running(&batch, 20, 4), [(1, 0.75), (2, 0.0)]);
}
