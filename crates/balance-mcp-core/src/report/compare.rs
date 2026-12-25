use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Report, TargetReport, bounds, round};
use crate::analysis::{Interval, Sample, Verdict, paired_difference};
use crate::engine::{Batch, Budget, Limits, Settings, SimError};
use crate::model::Model;
use crate::patch::{Applied, Patched};

/// Effect of a patch, measured on the same seeds before and after.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Comparison {
    /// Hash of the model before the change. Needed to apply a patch.
    pub model_hash: String,
    /// Seed of both batches.
    pub seed: u64,
    /// Runs in each batch.
    pub runs: usize,
    /// Policy the bot followed.
    pub policy: String,
    /// Params that the policy replaces, with the value it uses.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub overrides: IndexMap<String, f64>,
    /// The changes that were tested. Empty when two files are compared.
    pub changes: Vec<Applied>,
    /// Changed params that some policies replace with a value of their own, with
    /// the names of those policies. The change has no effect on them.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub fixed_by_profile: IndexMap<String, Vec<String>>,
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
    /// The acceptable range after the change.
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
    /// Fails if a simulation fails. The time limit covers all of them.
    pub fn new(patched: &Patched, settings: &Settings, limits: &Limits) -> Result<Self, SimError> {
        let models = (&patched.before, &patched.after);
        Self::within(models, &patched.changes, settings, &Budget::new(limits))
    }

    /// Simulates two versions of a model that may differ in any way. Targets,
    /// outcomes and metrics are matched by name; those found in only one version
    /// are left out.
    ///
    /// # Errors
    /// Fails if a simulation fails. The time limit covers all of them.
    pub fn of_models(
        before: &Model,
        after: &Model,
        settings: &Settings,
        limits: &Limits,
    ) -> Result<Self, SimError> {
        Self::within((before, after), &[], settings, &Budget::new(limits))
    }

    pub(crate) fn within(
        (old_model, new_model): (&Model, &Model),
        changes: &[Applied],
        settings: &Settings,
        budget: &Budget,
    ) -> Result<Self, SimError> {
        let old_sample = Sample::take(old_model, settings, budget)?;
        let new_sample = Sample::take(new_model, settings, budget)?;
        let before = Report::new(old_model, &old_sample);
        let after = Report::new(new_model, &new_sample);
        let (old, new) = (&old_sample.batch, &new_sample.batch);
        let share = |batch: &Batch, outcome: usize| -> Vec<f64> {
            let hit = |o: &u32| f64::from(u8::from(*o as usize == outcome));
            batch.outcomes.iter().map(hit).collect()
        };
        let outcomes = before.outcomes.iter().enumerate();
        let metrics = before.metrics.iter().enumerate();
        Ok(Self {
            model_hash: before.model_hash.clone(),
            seed: before.seed,
            runs: before.runs,
            policy: before.policy.clone(),
            overrides: after.overrides.clone(),
            changes: changes.to_vec(),
            fixed_by_profile: new_model.fixed_by_profile(changes.iter().map(|c| c.path.as_str())),
            verdict_before: before.verdict,
            verdict_after: after.verdict,
            targets: before
                .targets
                .iter()
                .filter_map(|a| {
                    let b = after.targets.iter().find(|b| b.id == a.id)?;
                    Some(TargetChange {
                        id: a.id.clone(),
                        range: b.range,
                        before: value(a),
                        after: value(b),
                    })
                })
                .collect(),
            outcomes: outcomes
                .filter_map(|(i, (name, a))| {
                    let (j, _, b) = after.outcomes.get_full(name)?;
                    let change = paired_difference(share(old, i), share(new, j));
                    Some((name.clone(), difference(a.share, b.share, &change)))
                })
                .collect(),
            metrics: metrics
                .filter_map(|(i, (name, a))| {
                    let (j, _, b) = after.metrics.get_full(name)?;
                    let change = paired_difference(old.metric(i), new.metric(j));
                    Some((name.clone(), difference(a.mean, b.mean, &change)))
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
