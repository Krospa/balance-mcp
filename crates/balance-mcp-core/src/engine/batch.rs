//! Many runs in parallel, with results in run order.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use rayon::prelude::*;

use super::SimError;
use super::run::{Failure, Purposes, Runner};
use crate::model::Model;

const CHUNK: usize = 64;

/// What to simulate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Number of runs.
    pub runs: usize,
    /// Seed of the whole batch.
    pub seed: u64,
    /// Policy name; the model's first policy if `None`.
    pub policy: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            runs: 5_000,
            seed: 42,
            policy: None,
        }
    }
}

/// Caps on one simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Most runs allowed.
    pub max_runs: usize,
    /// Most wall time allowed. Checked between runs.
    pub max_time: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_runs: 1_000_000,
            max_time: Duration::from_secs(60),
        }
    }
}

/// Raw results of all runs, indexed by run ID.
#[derive(Debug, Clone, PartialEq)]
pub struct Batch {
    /// Seed the batch was made with.
    pub seed: u64,
    /// Name of the policy that was used.
    pub policy: String,
    /// Outcome index of each run.
    pub outcomes: Vec<u32>,
    /// Last step of each run, or `None` if the clock ran out.
    pub ended_at: Vec<Option<u32>>,
    /// Metric values, grouped by run.
    metrics: Vec<f64>,
    metric_count: usize,
    /// Number of runs that took each item.
    pub taken: Vec<u64>,
    /// Step at which each upgrade reached its last tier, or 0, grouped by run.
    maxed_at: Vec<u32>,
    upgrade_count: usize,
}

impl Batch {
    /// Number of runs.
    pub fn runs(&self) -> usize {
        self.outcomes.len()
    }

    /// Values of one metric in run order.
    pub fn metric(&self, index: usize) -> impl Iterator<Item = f64> {
        let stride = self.metric_count.max(1);
        self.metrics.iter().skip(index).step_by(stride).copied()
    }

    /// For one upgrade, the step at which each run that got there reached the last tier.
    pub fn maxed_at(&self, upgrade: usize) -> impl Iterator<Item = u32> {
        let stride = self.upgrade_count.max(1);
        let steps = self.maxed_at.iter().skip(upgrade).step_by(stride);
        steps.copied().filter(|step| *step > 0)
    }

    /// Replaces the values of a single-metric batch.
    #[cfg(test)]
    pub(crate) fn set_metric_for_test(&mut self, value: impl Fn(usize) -> f64) {
        self.metrics = (0..self.runs()).map(value).collect();
    }
}

struct Chunk<'a> {
    first_run: usize,
    outcomes: &'a mut [u32],
    ended_at: &'a mut [Option<u32>],
    metrics: &'a mut [f64],
    maxed_at: &'a mut [u32],
}

/// Runs a model many times. The result does not depend on the thread count.
///
/// # Errors
/// Fails on settings outside the limits, on the first run (by ID) whose
/// calculation fails, or when the time limit is reached.
pub fn simulate(model: &Model, settings: &Settings, limits: &Limits) -> Result<Batch, SimError> {
    simulate_without(model, settings, limits, None)
}

/// Like [`simulate`], but the bot never takes the `banned` item. Offers are
/// drawn as usual and the item is then struck from them, so everything else
/// stays paired with a batch that has no ban.
pub(crate) fn simulate_without(
    model: &Model,
    settings: &Settings,
    limits: &Limits,
    banned: Option<usize>,
) -> Result<Batch, SimError> {
    if !(1..=limits.max_runs).contains(&settings.runs) {
        return Err(SimError::Settings(format!(
            "runs must be from 1 to {}",
            limits.max_runs
        )));
    }
    let policy = policy_index(model, settings.policy.as_deref())?;
    let program = model.program_for(policy);
    let metric_count = program.metrics.len();
    // A model without metrics still needs a non-zero stride to split work.
    let stride = metric_count.max(1);
    let upgrade_count = program.shop.upgrades.len();
    let upgrade_stride = upgrade_count.max(1);
    let mut batch = Batch {
        seed: settings.seed,
        policy: program.policies[policy].name.clone(),
        outcomes: vec![0; settings.runs],
        ended_at: vec![None; settings.runs],
        metrics: vec![0.0; settings.runs * stride],
        metric_count,
        taken: Vec::new(),
        maxed_at: vec![0; settings.runs * upgrade_stride],
        upgrade_count,
    };
    let taken: Vec<AtomicU64> = program.items.iter().map(|_| AtomicU64::new(0)).collect();
    let purposes = Purposes::new(program);
    let started = Instant::now();
    let late = AtomicBool::new(false);

    let failure = batch
        .outcomes
        .par_chunks_mut(CHUNK)
        .zip(batch.ended_at.par_chunks_mut(CHUNK))
        .zip(batch.metrics.par_chunks_mut(CHUNK * stride))
        .zip(batch.maxed_at.par_chunks_mut(CHUNK * upgrade_stride))
        .enumerate()
        .map(|(i, (((outcomes, ended_at), metrics), maxed_at))| Chunk {
            first_run: i * CHUNK,
            outcomes,
            ended_at,
            metrics,
            maxed_at,
        })
        .map_init(
            || Runner::new(program, &purposes, policy, settings.seed).without(banned),
            |runner, chunk| {
                for i in 0..chunk.outcomes.len() {
                    if late.load(Ordering::Relaxed) || started.elapsed() > limits.max_time {
                        late.store(true, Ordering::Relaxed);
                        return None;
                    }
                    let run = (chunk.first_run + i) as u64;
                    let metrics = &mut chunk.metrics[i * stride..][..metric_count];
                    match runner.run(run, metrics) {
                        Ok(ending) => {
                            chunk.outcomes[i] = ending.outcome as u32;
                            chunk.ended_at[i] = ending.ended.then_some(ending.step);
                            chunk.maxed_at[i * upgrade_stride..][..upgrade_count]
                                .copy_from_slice(runner.maxed_at());
                            for (count, stacks) in taken.iter().zip(runner.stacks()) {
                                if *stacks > 0 {
                                    count.fetch_add(1, Ordering::Relaxed);
                                }
                            }
                        }
                        Err(failure) => return Some((run, failure)),
                    }
                }
                None
            },
        )
        .reduce(|| None, earliest);

    if late.load(Ordering::Relaxed) {
        return Err(SimError::TimeLimit {
            seconds: limits.max_time.as_secs_f64(),
        });
    }
    batch.taken = taken.into_iter().map(AtomicU64::into_inner).collect();
    match failure {
        None => Ok(batch),
        Some((run, failure)) => Err(failure.explain(program, run, settings.seed)),
    }
}

/// Finds a policy by name; the first one if no name is given.
pub(super) fn policy_index(model: &Model, name: Option<&str>) -> Result<usize, SimError> {
    let Some(name) = name else { return Ok(0) };
    model.policies().position(|p| p == name).ok_or_else(|| {
        let known: Vec<&str> = model.policies().collect();
        SimError::Settings(format!(
            "unknown policy '{name}'; available: {}",
            known.join(", ")
        ))
    })
}

/// Picks the lowest run ID, so that the same error is reported every time.
fn earliest(a: Option<(u64, Failure)>, b: Option<(u64, Failure)>) -> Option<(u64, Failure)> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if b.0 < a.0 { b } else { a }),
        (a, b) => a.or(b),
    }
}
