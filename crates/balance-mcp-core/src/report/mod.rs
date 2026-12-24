//! The compact report that every front end shows.

mod compare;
mod describe;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Serialize;

use crate::analysis::{Interval, Sorted, TargetResult, Verdict, evaluate, still_running, wilson};
use crate::engine::Batch;
use crate::model::Model;

pub use compare::{Comparison, Difference, TargetChange, TargetValue};
pub use describe::{Description, TargetSummary};

const CURVE_POINTS: u32 = 20;
const EXTREME_RUNS: usize = 3;

/// Summary of a batch. The same model, seed, run count and version always give
/// the same report; it holds no timings for that reason.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Report {
    /// balance-mcp version.
    pub version: &'static str,
    /// Identifies the model's content.
    pub model_hash: String,
    /// Seed of the batch.
    pub seed: u64,
    /// Number of runs.
    pub runs: usize,
    /// Policy the bot followed.
    pub policy: String,
    /// `FAIL` if any target fails, else `INCONCLUSIVE` if any is, else `PASS`.
    /// `None` if the model has no targets.
    pub verdict: Option<Verdict>,
    /// Target results in file order.
    pub targets: Vec<TargetReport>,
    /// Share of runs per outcome.
    pub outcomes: IndexMap<String, Share>,
    /// Summary of each metric.
    pub metrics: IndexMap<String, MetricReport>,
    /// Points of `[time, share of runs still going]`.
    pub still_running: Vec<(f64, f64)>,
}

/// A share of runs and its 95% confidence interval.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Share {
    /// Fraction of runs, 0 to 1.
    pub share: f64,
    /// 95% confidence interval.
    pub ci95: [f64; 2],
}

/// One target's result.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct TargetReport {
    /// Name from the model file.
    pub id: String,
    /// Whether it is met.
    pub verdict: Verdict,
    /// Measured value; `None` if it cannot be computed.
    pub value: Option<f64>,
    /// 95% confidence interval of the value.
    pub ci95: Option<[f64; 2]>,
    /// The acceptable range.
    pub range: [Option<f64>; 2],
    /// Runs that would probably settle an inconclusive result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_runs: Option<usize>,
}

/// Summary of one metric.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[allow(missing_docs)]
pub struct MetricReport {
    pub mean: f64,
    pub p10: f64,
    pub p50: f64,
    pub p90: f64,
    pub p99: f64,
    /// Run IDs with the lowest values.
    pub lowest_runs: Vec<u64>,
    /// Run IDs with the highest values.
    pub highest_runs: Vec<u64>,
}

impl Report {
    /// Summarises a batch made from `model`.
    pub fn new(model: &Model, batch: &Batch) -> Self {
        let program = &model.program;
        let sorted: Vec<Sorted> = (0..program.metrics.len())
            .map(|i| Sorted::new(batch, i))
            .collect();
        let targets: Vec<TargetReport> = model
            .targets()
            .iter()
            .map(|t| {
                let result = evaluate(t, batch, &sorted);
                target_report(&t.id, [t.low, t.high], &result)
            })
            .collect();
        let mut counts = vec![0; program.outcomes.len()];
        for outcome in &batch.outcomes {
            counts[*outcome as usize] += 1;
        }
        let share = |count: usize| {
            let i = wilson(count, batch.runs());
            Share {
                share: round(i.estimate),
                ci95: bounds(&i),
            }
        };
        let curve = still_running(batch, program.max_steps, CURVE_POINTS);
        Self {
            version: env!("CARGO_PKG_VERSION"),
            model_hash: model.hash().into(),
            seed: batch.seed,
            runs: batch.runs(),
            policy: batch.policy.clone(),
            verdict: overall(&targets),
            targets,
            outcomes: model
                .outcomes()
                .map(String::from)
                .zip(counts.into_iter().map(share))
                .collect(),
            metrics: model
                .metrics()
                .map(String::from)
                .zip(sorted.iter().map(metric_report))
                .collect(),
            still_running: curve
                .into_iter()
                .map(|(step, share)| (round(f64::from(step) * program.step), round(share)))
                .collect(),
        }
    }
}

fn overall(targets: &[TargetReport]) -> Option<Verdict> {
    let any = |v| targets.iter().any(|t| t.verdict == v);
    if targets.is_empty() {
        None
    } else if any(Verdict::Fail) {
        Some(Verdict::Fail)
    } else if any(Verdict::Inconclusive) {
        Some(Verdict::Inconclusive)
    } else {
        Some(Verdict::Pass)
    }
}

fn target_report(id: &str, range: [Option<f64>; 2], result: &TargetResult) -> TargetReport {
    TargetReport {
        id: id.into(),
        verdict: result.verdict,
        value: result.interval.map(|i| round(i.estimate)),
        ci95: result.interval.as_ref().map(bounds),
        range,
        suggested_runs: result.suggested_runs,
    }
}

fn metric_report(sorted: &Sorted) -> MetricReport {
    let percentile = |p| round(sorted.percentile(p).estimate);
    let (lowest_runs, highest_runs) = sorted.extremes(EXTREME_RUNS);
    MetricReport {
        mean: round(sorted.mean().estimate),
        p10: percentile(10),
        p50: percentile(50),
        p90: percentile(90),
        p99: percentile(99),
        lowest_runs,
        highest_runs,
    }
}

fn bounds(interval: &Interval) -> [f64; 2] {
    [round(interval.low), round(interval.high)]
}

/// Keeps five significant digits, which is more than sampling noise justifies
/// and keeps reports small for agents.
pub(crate) fn round(value: f64) -> f64 {
    format!("{value:.4e}").parse().unwrap_or(value)
}
