use std::ops::Range;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Serialize;

use super::{AnalysisError, FixedParam, Sample, Verdict, candidates};
use crate::engine::{Batch, Budget, Limits, Settings};
use crate::model::{Measure, Model, Quantity, Target, Tunable};
use crate::patch::{Change, patch};
use crate::report::round;

/// Runs are split into this many blocks to estimate the noise of any statistic.
const BLOCKS: usize = 20;
/// Student's t for a 95% interval with `BLOCKS - 1` degrees of freedom.
const T: f64 = 2.093;
/// Rows worth showing.
const MAX_ROWS: usize = 15;

/// Which numbers move a target most.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Sensitivity {
    /// Identifies the model's content.
    pub model_hash: String,
    /// Seed of every batch.
    pub seed: u64,
    /// Runs per batch.
    pub runs: usize,
    /// Policy the bot followed.
    pub policy: String,
    /// Params that the policy replaces, with the value it uses.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub overrides: IndexMap<String, f64>,
    /// The target that was studied.
    pub target: String,
    /// Its value in the model as it is.
    pub value: Option<f64>,
    /// Its acceptable range.
    pub range: [Option<f64>; 2],
    /// Numbers from most to least influential.
    pub influences: Vec<Influence>,
    /// Params that were skipped because the policy replaces them. Patching the
    /// param cannot change this policy's results.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(default)]
    pub fixed_by_profile: Vec<FixedParam>,
    /// Number of less influential rows that were left out.
    pub omitted: usize,
}

/// Effect of nudging one number down and up.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Influence {
    /// JSON Pointer of the tunable.
    pub path: String,
    /// The two values that were tried: 5% of the bounds' width to each side of
    /// the current value, or 5% of the value if it has no bounds.
    pub tried: [f64; 2],
    /// The target's value at each. `null` if it cannot be computed.
    pub target_at: [Option<f64>; 2],
    /// Difference between the two.
    pub change: Option<f64>,
    /// 95% confidence interval of the difference. If it includes 0, the number
    /// may have no effect.
    pub ci95: Option<[f64; 2]>,
}

/// Nudges every unlocked tunable and measures the effect on one target.
///
/// By default the target is the first that is not met, else the first. `only`
/// limits the search to these paths and everything below them.
///
/// # Errors
/// Fails if the model is invalid, the request does not fit it, or a simulation
/// fails. The time limit covers all simulations.
pub fn sensitivity(
    text: &str,
    target: Option<&str>,
    only: &[String],
    settings: &Settings,
    limits: &Limits,
) -> Result<Sensitivity, AnalysisError> {
    let model = Model::from_json(text).map_err(crate::PatchError::from)?;
    let tunables = candidates(&model, only, settings.policy.as_deref())?;
    let budget = Budget::new(limits);
    let sample = Sample::take(&model, settings, &budget)?;
    let target = choose(&model, &sample, target)?;

    let mut influences = Vec::new();
    for tunable in tunables.free {
        let tried = nudged(tunable);
        if tried[0] == tried[1] {
            continue;
        }
        let batch = |value| -> Result<Batch, AnalysisError> {
            let change = Change {
                path: tunable.path.clone(),
                value,
            };
            Ok(budget.simulate(&patch(text, &[change])?.after, settings)?)
        };
        let (low, high) = (batch(tried[0])?, batch(tried[1])?);
        influences.push(influence(tunable, tried, target.measure, &low, &high));
    }
    let strength = |i: &Influence| i.change.map_or(-1.0, f64::abs);
    influences.sort_by(|a, b| strength(b).total_cmp(&strength(a)));
    let omitted = influences.len().saturating_sub(MAX_ROWS);
    influences.truncate(MAX_ROWS);
    Ok(Sensitivity {
        model_hash: model.hash().into(),
        seed: settings.seed,
        runs: settings.runs,
        policy: sample.batch.policy.clone(),
        overrides: model.overrides(&sample.batch.policy),
        target: target.id.clone(),
        value: statistic(target.measure, &sample.batch, 0..settings.runs).map(round),
        range: [target.low, target.high],
        influences,
        fixed_by_profile: tunables.fixed,
        omitted,
    })
}

fn choose<'m>(
    model: &'m Model,
    sample: &Sample,
    id: Option<&str>,
) -> Result<&'m Target, AnalysisError> {
    let usable = |t: &&Target| !matches!(t.measure, Measure::ItemImpact(_));
    let mut targets = model.targets().iter().filter(usable);
    match id {
        Some(id) => targets.find(|t| t.id == id).ok_or_else(|| {
            let known: Vec<&str> = model
                .targets()
                .iter()
                .filter(usable)
                .map(|t| t.id.as_str())
                .collect();
            AnalysisError::Request(format!(
                "'{id}' is not a target on an outcome or metric; available: {}",
                known.join(", ")
            ))
        }),
        None => targets
            .clone()
            .find(|t| sample.check(t).verdict != Verdict::Pass)
            .or_else(|| targets.next())
            .ok_or_else(|| {
                AnalysisError::Request("the model has no target on an outcome or metric".into())
            }),
    }
}

fn nudged(tunable: &Tunable) -> [f64; 2] {
    let value = tunable.value;
    let (size, [low, high]) = match tunable.bounds {
        Some(b) => (0.05 * (b[1] - b[0]), b),
        None if value == 0.0 => (0.05, [f64::MIN, f64::MAX]),
        None => (0.05 * value.abs(), [f64::MIN, f64::MAX]),
    };
    [value - size, value + size].map(|v| round(v).clamp(low, high))
}

fn influence(
    tunable: &Tunable,
    tried: [f64; 2],
    measure: Measure,
    low: &Batch,
    high: &Batch,
) -> Influence {
    let runs = low.runs();
    let difference = |range: Range<usize>| {
        let before = statistic(measure, low, range.clone())?;
        Some(statistic(measure, high, range)? - before)
    };
    let change = difference(0..runs);
    // Both batches use the same seeds, so block differences are paired too.
    let blocks: Option<Vec<f64>> = (runs >= BLOCKS * 10)
        .then(|| {
            let edge = |i: usize| runs * i / BLOCKS;
            let blocks = 0..BLOCKS;
            blocks.map(|i| difference(edge(i)..edge(i + 1))).collect()
        })
        .flatten();
    let half = blocks.map(|d| {
        let n = d.len() as f64;
        let mean = d.iter().sum::<f64>() / n;
        let squares: f64 = d.iter().map(|v| (v - mean).powi(2)).sum();
        T * (squares / (n - 1.0) / n).sqrt()
    });
    let whole = |batch| statistic(measure, batch, 0..runs).map(round);
    Influence {
        path: tunable.path.clone(),
        tried,
        target_at: [whole(low), whole(high)],
        change: change.map(round),
        ci95: change
            .zip(half)
            .map(|(change, half)| [round(change - half), round(change + half)]),
    }
}

/// A target's value over part of a batch.
fn statistic(measure: Measure, batch: &Batch, runs: Range<usize>) -> Option<f64> {
    let count = runs.len();
    match measure {
        Measure::OutcomeShare(outcome) => {
            let hits = batch.outcomes[runs].iter();
            let hits = hits.filter(|o| **o as usize == outcome).count();
            Some(hits as f64 / count as f64)
        }
        Measure::Metric(metric, quantity) => {
            let mut values: Vec<f64> = batch.metric(metric).skip(runs.start).take(count).collect();
            if quantity == Quantity::Mean {
                return Some(values.iter().sum::<f64>() / count as f64);
            }
            values.sort_by(f64::total_cmp);
            let at = |p: u8| {
                let rank = (count as f64 * f64::from(p) / 100.0).ceil() as usize;
                values[rank.clamp(1, count) - 1]
            };
            match quantity {
                Quantity::Mean => None,
                Quantity::Percentile(p) => Some(at(p)),
                Quantity::Ratio(a, b) => (at(b) > 0.0).then(|| at(a) / at(b)),
            }
        }
        Measure::ItemImpact(_) => None,
    }
}
