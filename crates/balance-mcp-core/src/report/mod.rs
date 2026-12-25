//! The compact report that every front end shows.

mod compare;
mod describe;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Serialize;

use crate::analysis::{Interval, Sample, Sorted, TargetResult, Verdict, still_running, wilson};
use crate::engine::{Batch, Budget, Limits, Settings, SimError};
use crate::model::{Model, Target};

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
    /// Params that the policy replaces, with the value it uses.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub overrides: IndexMap<String, f64>,
    /// `FAIL` if any target fails, else `INCONCLUSIVE` if any is, else `PASS`.
    /// `None` if the model has no targets.
    pub verdict: Option<Verdict>,
    /// Target results in file order.
    pub targets: Vec<TargetReport>,
    /// Share of runs per outcome.
    pub outcomes: IndexMap<String, Share>,
    /// Summary of each metric.
    pub metrics: IndexMap<String, MetricReport>,
    /// When each upgrade reached its last tier.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub upgrades: IndexMap<String, UpgradeReport>,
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
    /// For a target on all items, the item that decides the result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// Runs that would probably settle an inconclusive result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_runs: Option<usize>,
}

/// How far runs got with one upgrade.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct UpgradeReport {
    /// Share of runs that never reached the last tier.
    pub never_maxed: f64,
    /// Mean time at which the last tier was bought, over the runs that got
    /// there. `null` if none did. Read it together with `never_maxed`: if only
    /// the luckiest runs get there, the mean looks early.
    pub mean_time: Option<f64>,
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
    /// Simulates a model and summarises the result.
    ///
    /// # Errors
    /// Fails if a simulation fails. The time limit covers all of them; a target
    /// on items needs one extra simulation per item.
    pub fn run(model: &Model, settings: &Settings, limits: &Limits) -> Result<Self, SimError> {
        Ok(Self::run_with_batch(model, settings, limits)?.0)
    }

    /// Like [`run`](Self::run), but also returns the results of each run.
    ///
    /// # Errors
    /// The same as for [`run`](Self::run).
    pub fn run_with_batch(
        model: &Model,
        settings: &Settings,
        limits: &Limits,
    ) -> Result<(Self, Batch), SimError> {
        let budget = Budget::new(limits);
        let sample = Sample::take(model, settings, &budget)?;
        Ok((Self::new(model, &sample), sample.batch))
    }

    pub(crate) fn new(model: &Model, sample: &Sample) -> Self {
        let program = &model.program;
        let batch = &sample.batch;
        let targets: Vec<TargetReport> = model
            .targets()
            .iter()
            .map(|t| target_report(model, t, &sample.check(t)))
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
            overrides: model.overrides(&batch.policy),
            verdict: Verdict::overall(targets.iter().map(|t| t.verdict)),
            targets,
            outcomes: model
                .outcomes()
                .map(String::from)
                .zip(counts.into_iter().map(share))
                .collect(),
            metrics: model
                .metrics()
                .map(String::from)
                .zip(sample.sorted.iter().map(metric_report))
                .collect(),
            upgrades: model
                .upgrades()
                .enumerate()
                .map(|(i, name)| (name.into(), upgrade_report(batch, i, program.step)))
                .collect(),
            still_running: curve
                .into_iter()
                .map(|(step, share)| (round(f64::from(step) * program.step), round(share)))
                .collect(),
        }
    }
}

fn target_report(model: &Model, target: &Target, result: &TargetResult) -> TargetReport {
    TargetReport {
        id: target.id.clone(),
        verdict: result.verdict,
        value: result.interval.map(|i| round(i.estimate)),
        ci95: result.interval.as_ref().map(bounds),
        range: [target.low, target.high],
        item: result
            .item
            .and_then(|i| model.items().nth(i))
            .map(String::from),
        suggested_runs: result.suggested_runs,
    }
}

fn upgrade_report(batch: &Batch, index: usize, step: f64) -> UpgradeReport {
    let (mut count, mut total) = (0_usize, 0.0);
    for at in batch.maxed_at(index) {
        count += 1;
        total += f64::from(at) * step;
    }
    UpgradeReport {
        never_maxed: round(1.0 - count as f64 / batch.runs() as f64),
        mean_time: (count > 0).then(|| round(total / count as f64)),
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

pub(crate) fn bounds(interval: &Interval) -> [f64; 2] {
    [round(interval.low), round(interval.high)]
}

/// Keeps five significant digits, which is more than sampling noise justifies
/// and keeps reports small for agents.
pub(crate) fn round(value: f64) -> f64 {
    format!("{value:.4e}").parse().unwrap_or(value)
}
