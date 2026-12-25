use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Serialize;

use super::AnalysisError;
use super::sample::{ablate, impact};
use crate::engine::{Batch, Budget, Limits, Settings};
use crate::model::Model;
use crate::report::{bounds, round};

/// What each item is worth.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ItemImpacts {
    /// Identifies the model's content.
    pub model_hash: String,
    /// Seed of every batch.
    pub seed: u64,
    /// Runs per item.
    pub runs: usize,
    /// Policy the bot followed.
    pub policy: String,
    /// Params that the policy replaces, with the value it uses.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub overrides: IndexMap<String, f64>,
    /// The outcome share or mean metric that the impact is measured on.
    pub measure: String,
    /// Its value with all items available.
    pub value: f64,
    /// Items from the highest impact to the lowest.
    pub items: Vec<ItemImpact>,
}

/// What one item is worth.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct ItemImpact {
    /// Item name.
    pub item: String,
    /// Share of runs in which the bot took it.
    pub taken: f64,
    /// Change in the measure from having the item instead of the bot's next
    /// choice. Below 0, having the item lowers the measure compared with
    /// what it displaces.
    pub impact: f64,
    /// 95% confidence interval of the impact.
    pub ci95: [f64; 2],
}

/// Measures each item by replaying the same runs with it banned.
///
/// `measure` names an outcome or a metric. By default it is the outcome of the
/// first target that has one, else the first metric, else the first outcome.
///
/// # Errors
/// Fails on an unknown measure, on a model without items, or if a simulation
/// fails. The time limit covers all simulations.
pub fn item_impact(
    model: &Model,
    measure: Option<&str>,
    settings: &Settings,
    limits: &Limits,
) -> Result<ItemImpacts, AnalysisError> {
    if model.items().next().is_none() {
        return Err(AnalysisError::Request("the model has no items".into()));
    }
    let (name, focus) = Focus::find(model, measure)?;
    let budget = Budget::new(limits);
    let batch = budget.simulate(model, settings)?;
    let without = ablate(model, settings, &budget, &batch)?;
    let values = focus.values(&batch);
    let mut items: Vec<ItemImpact> = model
        .items()
        .enumerate()
        .map(|(i, item)| {
            let interval = without
                .iter()
                .find(|(banned, _)| *banned == i)
                .map(|(_, other)| impact(&batch, other, |b| focus.values(b)));
            ItemImpact {
                item: item.into(),
                taken: round(batch.taken[i] as f64 / batch.runs() as f64),
                impact: interval.map_or(0.0, |v| round(v.estimate)),
                ci95: interval.map_or([0.0, 0.0], |v| bounds(&v)),
            }
        })
        .collect();
    items.sort_by(|a, b| b.impact.total_cmp(&a.impact));
    Ok(ItemImpacts {
        model_hash: model.hash().into(),
        seed: batch.seed,
        runs: batch.runs(),
        policy: batch.policy.clone(),
        overrides: model.overrides(&batch.policy),
        measure: name,
        value: round(values.iter().sum::<f64>() / batch.runs() as f64),
        items,
    })
}

/// One number per run.
#[derive(Clone, Copy)]
enum Focus {
    Outcome(usize),
    Metric(usize),
}

impl Focus {
    fn find(model: &Model, name: Option<&str>) -> Result<(String, Self), AnalysisError> {
        let outcome = |i: usize| {
            let name = model.outcomes().nth(i).unwrap_or_default();
            (format!("share of '{name}'"), Self::Outcome(i))
        };
        let metric = |i: usize| {
            let name = model.metrics().nth(i).unwrap_or_default();
            (format!("mean {name}"), Self::Metric(i))
        };
        let Some(name) = name else {
            let targeted = model.targets().iter().find_map(|t| match t.measure {
                crate::model::Measure::OutcomeShare(i) => Some(outcome(i)),
                _ => None,
            });
            let first_metric = || model.metrics().next().map(|_| metric(0));
            return Ok(targeted.or_else(first_metric).unwrap_or_else(|| outcome(0)));
        };
        let known_metric = model.metrics().position(|m| m == name).map(metric);
        let known_outcome = || model.outcomes().position(|o| o == name).map(outcome);
        known_metric.or_else(known_outcome).ok_or_else(|| {
            let known: Vec<&str> = model.metrics().chain(model.outcomes()).collect();
            AnalysisError::Request(format!(
                "unknown measure '{name}'; available: {}",
                known.join(", ")
            ))
        })
    }

    fn values(self, batch: &Batch) -> Vec<f64> {
        match self {
            Self::Metric(i) => batch.metric(i).collect(),
            Self::Outcome(i) => {
                let hit = |o: &u32| f64::from(u8::from(*o as usize == i));
                batch.outcomes.iter().map(hit).collect()
            }
        }
    }
}
