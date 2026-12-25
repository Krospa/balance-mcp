use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Serialize;

use crate::model::{Measure, Model, Quantity, Target, Tunable};

/// What a model contains and what may be changed in it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Description {
    /// Identifies the model's content.
    pub model_hash: String,
    /// Display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What the model represents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Longest possible run, in time units.
    pub max_time: f64,
    /// Name of the time unit. May be empty.
    pub time_unit: String,
    /// Bot policies. The first is the default.
    pub policies: Vec<String>,
    /// Per policy, the params it replaces, with the value it uses. A patch to
    /// such a param does not affect that policy.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub overrides: IndexMap<String, IndexMap<String, f64>>,
    /// Upgrades in the shop.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(default)]
    pub upgrades: Vec<String>,
    /// Ways a run can end.
    pub outcomes: Vec<String>,
    /// What is measured.
    pub metrics: Vec<String>,
    /// Design goals.
    pub targets: Vec<TargetSummary>,
    /// Numbers that a patch may change, unless they are locked.
    pub tunables: Vec<Tunable>,
}

/// A design goal in readable form.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct TargetSummary {
    /// Name from the model file.
    pub id: String,
    /// What is measured, such as `share of 'win'` or `peak_dps p99/p50`.
    pub measure: String,
    /// The acceptable range. `null` means no limit.
    pub range: [Option<f64>; 2],
}

impl Description {
    /// Describes a model.
    pub fn new(model: &Model) -> Self {
        let owned = |names: &mut dyn Iterator<Item = &str>| names.map(String::from).collect();
        Self {
            model_hash: model.hash().into(),
            name: model.name().map(String::from),
            description: model.description().map(String::from),
            max_time: f64::from(model.max_steps()) * model.step(),
            time_unit: model.time_unit().into(),
            policies: owned(&mut model.policies()),
            overrides: model
                .policies()
                .map(|policy| (policy.to_owned(), model.overrides(policy)))
                .filter(|(_, overrides)| !overrides.is_empty())
                .collect(),
            upgrades: owned(&mut model.upgrades()),
            outcomes: owned(&mut model.outcomes()),
            metrics: owned(&mut model.metrics()),
            targets: model.targets().iter().map(|t| summary(model, t)).collect(),
            tunables: model.tunables().to_vec(),
        }
    }
}

fn summary(model: &Model, target: &Target) -> TargetSummary {
    let measure = match target.measure {
        Measure::OutcomeShare(i) => {
            format!("share of '{}'", model.outcomes().nth(i).unwrap_or_default())
        }
        Measure::ItemImpact(i) => {
            let name = model.metrics().nth(i).unwrap_or_default();
            format!("effect of every item on mean {name}")
        }
        Measure::Metric(i, quantity) => {
            let name = model.metrics().nth(i).unwrap_or_default();
            match quantity {
                Quantity::Mean => format!("{name} mean"),
                Quantity::Percentile(p) => format!("{name} p{p}"),
                Quantity::Ratio(a, b) => format!("{name} p{a}/p{b}"),
            }
        }
    };
    TargetSummary {
        id: target.id.clone(),
        measure,
        range: [target.low, target.high],
    }
}
