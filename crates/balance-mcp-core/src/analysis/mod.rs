//! Statistics over a batch of runs.

mod stats;
mod targets;

pub use stats::{Interval, Sorted, paired_difference, still_running, wilson};
pub use targets::{TargetResult, Verdict, evaluate};

#[cfg(test)]
mod tests;
