//! Runs compiled models.

mod batch;
mod budget;
mod rng;
mod run;
mod shop;
mod trace;

use crate::expr::MathFault;

pub use batch::{Batch, Limits, Settings, simulate};
pub(crate) use budget::Budget;
pub use trace::{Event, Samples, Trace, inspect};

/// Why a simulation did not produce a result.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SimError {
    /// The settings do not fit the model or the limits.
    #[error("{0}")]
    Settings(String),
    /// A calculation failed during a run.
    #[error("{fault} in {place} at step {step} of run {run} (seed {seed})")]
    Fault {
        /// What went wrong.
        fault: MathFault,
        /// JSON Pointer to the rule or expression at fault.
        place: String,
        /// Step of the run, or 0 for the initial state.
        step: u32,
        /// Lowest run ID that failed.
        run: u64,
        /// Seed of the batch.
        seed: u64,
    },
    /// The time limit was reached. No partial result is returned.
    #[error("stopped after the {seconds} s time limit; use fewer runs or raise the limit")]
    TimeLimit {
        /// The limit that was reached.
        seconds: f64,
    },
}

#[cfg(test)]
mod shop_tests;
#[cfg(test)]
mod tests;
