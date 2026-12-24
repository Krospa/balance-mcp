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

use crate::engine::SimError;
use crate::model::{Model, Tunable};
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

/// Unlocked tunables whose path is, or lies under, one of `only`.
fn candidates<'m>(model: &'m Model, only: &[String]) -> Result<Vec<&'m Tunable>, AnalysisError> {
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
    Ok(found)
}

#[cfg(test)]
mod tests;
