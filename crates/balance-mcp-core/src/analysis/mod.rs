//! Statistics over a batch of runs.

mod impact;
mod policies;
mod sample;
mod search;
mod sensitivity;
mod stats;
mod targets;

pub use impact::{ItemImpact, ItemImpacts, item_impact};
pub use policies::{PolicyResult, PolicyTable, PolicyTarget, compare_policies};
pub(crate) use sample::Sample;
pub use search::{Suggestion, Suggestions, suggest_patch};
pub use sensitivity::{Influence, Sensitivity, sensitivity};
pub use stats::{Interval, Sorted, paired_difference, still_running, wilson};
pub use targets::{TargetResult, Verdict};

use schemars::JsonSchema;
use serde::Serialize;

use crate::engine::SimError;
use crate::model::{Model, Tunable, param_path};
use crate::patch::PatchError;

/// Why an analysis did not produce a result.
#[derive(Debug, Clone, thiserror::Error)]
pub enum AnalysisError {
    /// The model or a patch is not valid.
    #[error(transparent)]
    Patch(#[from] PatchError),
    /// A simulation failed.
    #[error(transparent)]
    Sim(#[from] SimError),
    /// The request does not fit the model.
    #[error("{0}")]
    Request(String),
}

/// A param that the policy replaces with a value of its own.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct FixedParam {
    /// JSON Pointer of the param.
    pub path: String,
    /// The value that the policy uses.
    pub value: f64,
}

/// Numbers that an analysis may change.
struct Candidates<'m> {
    /// Unlocked tunables that affect the policy.
    free: Vec<&'m Tunable>,
    /// Unlocked tunables that the policy replaces.
    fixed: Vec<FixedParam>,
}

/// Unlocked tunables whose path is, or lies under, one of `only`.
fn candidates<'m>(
    model: &'m Model,
    only: &[String],
    policy: Option<&str>,
) -> Result<Candidates<'m>, AnalysisError> {
    let chosen = |t: &Tunable| {
        let under = |prefix: &String| {
            let rest = t.path.strip_prefix(prefix.trim_end_matches('/'));
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        only.is_empty() || only.iter().any(under)
    };
    let tunables = model.tunables().iter().filter(|t| !t.locked);
    let found: Vec<&Tunable> = tunables.filter(|t| chosen(t)).collect();
    if found.is_empty() {
        let message = "no unlocked tunable numbers match; see the model's tunables for valid paths";
        return Err(AnalysisError::Request(message.into()));
    }
    let policy = policy
        .or_else(|| model.policies().next())
        .unwrap_or_default();
    let overrides = model.overrides(policy);
    let replaced = |t: &Tunable| {
        let mut params = overrides.iter();
        params.find(|(name, _)| param_path(name) == t.path)
    };
    let fixed: Vec<FixedParam> = found
        .iter()
        .filter_map(|t| {
            Some(FixedParam {
                path: t.path.clone(),
                value: *replaced(t)?.1,
            })
        })
        .collect();
    let free: Vec<&Tunable> = found
        .into_iter()
        .filter(|t| replaced(t).is_none())
        .collect();
    if free.is_empty() {
        let message = format!("every matching number is fixed by profile '{policy}'");
        return Err(AnalysisError::Request(message));
    }
    Ok(Candidates { free, fixed })
}

#[cfg(test)]
mod tests;
