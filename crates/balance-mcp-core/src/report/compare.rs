use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Report, TargetReport, bounds, round};
use crate::analysis::{Interval, Verdict, paired_difference};
use crate::engine::{Batch, Limits, Settings, SimError, simulate};
use crate::patch::{Applied, Patched};

/// Effect of a patch, measured on the same seeds before and after.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Comparison {
    /// Hash of the model as it is on disk. Needed to apply the patch.
    pub model_hash: String,
    /// Seed of both batches.
    pub seed: u64,
    /// Runs in each batch.
    pub runs: usize,
    /// Policy the bot followed.
    pub policy: String,
    /// The changes that were tested.
    pub changes: Vec<Applied>,
    /// Overall verdict before the patch.
    pub verdict_before: Option<Verdict>,
    /// Overall verdict after the patch.
    pub verdict_after: Option<Verdict>,
    /// Each target before and after.
    pub targets: Vec<TargetChange>,
    /// Share of runs per outcome.
    pub outcomes: IndexMap<String, Difference>,
    /// Mean of each metric.
    pub metrics: IndexMap<String, Difference>,
}

/// One target before and after a patch.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct TargetChange {
    /// Name from the model file.
    pub id: String,
    /// The acceptable range.
    pub range: [Option<f64>; 2],
    /// Result before the patch.
    pub before: TargetValue,
    /// Result after the patch.
    pub after: TargetValue,
}

/// A target's verdict and measured value.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct TargetValue {
    /// Whether the target is met.
    pub verdict: Verdict,
    /// Measured value; `null` if it cannot be computed.
    pub value: Option<f64>,
    /// Runs that would probably settle an inconclusive result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_runs: Option<usize>,
}

/// A quantity before and after a patch.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Difference {
    /// Value before the patch.
    pub before: f64,
    /// Value after the patch.
    pub after: f64,
    /// `after - before`.
    pub change: f64,
    /// 95% confidence interval of the change. If it includes 0, the patch may
    /// have had no effect.
    pub ci95: [f64; 2],
}

impl Comparison {
    /// Simulates both versions of a patched model.
    ///
    /// # Errors
    /// Fails if either simulation fails. The time limit applies to each.
    pub fn new(patched: &Patched, settings: &Settings, limits: &Limits) -> Result<Self, SimError> {
        let old = simulate(&patched.before, settings, limits)?;
        let new = simulate(&patched.after, settings, limits)?;
        let before = Report::new(&patched.before, &old);
        let after = Report::new(&patched.after, &new);
        // A patch changes numbers only, so both models have the same outcomes,
        // metrics and targets in the same order.
        let share = |batch: &Batch, outcome: usize| -> Vec<f64> {
            let hit = |o: &u32| f64::from(u8::from(*o as usize == outcome));
            batch.outcomes.iter().map(hit).collect()
        };
        let outcomes = before.outcomes.iter().zip(&after.outcomes).enumerate();
        let metrics = before.metrics.iter().zip(&after.metrics).enumerate();
        Ok(Self {
            model_hash: before.model_hash.clone(),
            seed: before.seed,
            runs: before.runs,
            policy: before.policy.clone(),
            changes: patched.changes.clone(),
            verdict_before: before.verdict,
            verdict_after: after.verdict,
            targets: before
                .targets
                .iter()
                .zip(&after.targets)
                .map(|(a, b)| TargetChange {
                    id: a.id.clone(),
                    range: a.range,
                    before: value(a),
                    after: value(b),
                })
                .collect(),
            outcomes: outcomes
                .map(|(i, ((name, a), (_, b)))| {
                    let change = paired_difference(share(&old, i), share(&new, i));
                    (name.clone(), difference(a.share, b.share, &change))
                })
                .collect(),
            metrics: metrics
                .map(|(i, ((name, a), (_, b)))| {
                    let change = paired_difference(old.metric(i), new.metric(i));
                    (name.clone(), difference(a.mean, b.mean, &change))
                })
                .collect(),
        })
    }
}

fn value(target: &TargetReport) -> TargetValue {
    TargetValue {
        verdict: target.verdict,
        value: target.value,
        suggested_runs: target.suggested_runs,
    }
}

fn difference(before: f64, after: f64, change: &Interval) -> Difference {
    Difference {
        before,
        after,
        change: round(change.estimate),
        ci95: bounds(change),
    }
}
