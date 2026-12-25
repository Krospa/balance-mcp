use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Serialize;

use super::{Sample, Verdict};
use crate::engine::{Budget, Limits, Settings, SimError};
use crate::model::Model;
use crate::report::{Report, UpgradeReport};

/// The same model played by every policy.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PolicyTable {
    /// Identifies the model's content.
    pub model_hash: String,
    /// Seed of every batch.
    pub seed: u64,
    /// Runs per policy.
    pub runs: usize,
    /// Results per policy, in file order.
    pub policies: IndexMap<String, PolicyResult>,
}

/// How one policy did.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PolicyResult {
    /// Params that the policy replaces, with the value it uses.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub overrides: IndexMap<String, f64>,
    /// Overall verdict; `null` if the model has no targets.
    pub verdict: Option<Verdict>,
    /// Result of each target.
    pub targets: IndexMap<String, PolicyTarget>,
    /// Share of runs per outcome.
    pub outcomes: IndexMap<String, f64>,
    /// Mean of each metric.
    pub metrics: IndexMap<String, f64>,
    /// When each upgrade reached its last tier.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub upgrades: IndexMap<String, UpgradeReport>,
}

/// A target's result under one policy.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct PolicyTarget {
    /// Whether the target is met.
    pub verdict: Verdict,
    /// Measured value; `null` if it cannot be computed.
    pub value: Option<f64>,
}

/// Plays the model with each of its policies, on the same seed.
///
/// # Errors
/// Fails if a simulation fails. The time limit covers all of them.
pub fn compare_policies(
    model: &Model,
    runs: usize,
    seed: u64,
    limits: &Limits,
) -> Result<PolicyTable, SimError> {
    let budget = Budget::new(limits);
    let mut policies = IndexMap::new();
    for policy in model.policies() {
        let settings = Settings {
            runs,
            seed,
            policy: Some(policy.into()),
        };
        let report = Report::new(model, &Sample::take(model, &settings, &budget)?);
        let target = |t: crate::report::TargetReport| {
            let result = PolicyTarget {
                verdict: t.verdict,
                value: t.value,
            };
            (t.id, result)
        };
        let result = PolicyResult {
            overrides: report.overrides,
            upgrades: report.upgrades,
            verdict: report.verdict,
            targets: report.targets.into_iter().map(target).collect(),
            outcomes: report
                .outcomes
                .into_iter()
                .map(|(name, s)| (name, s.share))
                .collect(),
            metrics: report
                .metrics
                .into_iter()
                .map(|(name, m)| (name, m.mean))
                .collect(),
        };
        policies.insert(policy.to_owned(), result);
    }
    Ok(PolicyTable {
        model_hash: model.hash().into(),
        seed,
        runs,
        policies,
    })
}
