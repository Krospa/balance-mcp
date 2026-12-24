use std::time::Instant;

use super::batch::simulate_without;
use super::{Batch, Limits, Settings, SimError};
use crate::model::Model;

/// One time limit shared by the many simulations of an analysis.
pub(crate) struct Budget<'l> {
    limits: &'l Limits,
    started: Instant,
}

impl<'l> Budget<'l> {
    pub fn new(limits: &'l Limits) -> Self {
        Self {
            limits,
            started: Instant::now(),
        }
    }

    /// Share of the time that is used up, from 0 to 1 and beyond.
    pub fn used(&self) -> f64 {
        self.started.elapsed().as_secs_f64() / self.limits.max_time.as_secs_f64()
    }

    /// Highest run count allowed.
    pub fn max_runs(&self) -> usize {
        self.limits.max_runs
    }

    /// Simulates within the time that is left.
    pub fn simulate(&self, model: &Model, settings: &Settings) -> Result<Batch, SimError> {
        self.without(model, settings, None)
    }

    /// Simulates with one item banned.
    pub fn without(
        &self,
        model: &Model,
        settings: &Settings,
        banned: Option<usize>,
    ) -> Result<Batch, SimError> {
        let limits = Limits {
            max_time: self.limits.max_time.saturating_sub(self.started.elapsed()),
            ..*self.limits
        };
        simulate_without(model, settings, &limits, banned).map_err(|error| match error {
            // Report the limit that was asked for, not what was left of it.
            SimError::TimeLimit { .. } => SimError::TimeLimit {
                seconds: self.limits.max_time.as_secs_f64(),
            },
            other => other,
        })
    }
}
