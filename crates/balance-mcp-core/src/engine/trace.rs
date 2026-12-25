//! A detailed look at a single run.

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Serialize;

use super::SimError;
use super::batch::policy_index;
use super::run::{Moment, Purposes, Runner};
use crate::model::{Model, Program};

const MAX_SAMPLES: u32 = 20;
const MAX_EVENTS: usize = 200;

/// What happened in one run. It is the same run that a batch with this seed has
/// under this ID.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Trace {
    /// Identifies the model's content.
    pub model_hash: String,
    /// Seed of the batch the run belongs to.
    pub seed: u64,
    /// Run ID.
    pub run: u64,
    /// Policy the bot followed.
    pub policy: String,
    /// How the run ended.
    pub outcome: String,
    /// Time of the last step.
    pub time: f64,
    /// Final value of each metric.
    pub metrics: IndexMap<String, f64>,
    /// Items owned at the end, with their stacks.
    pub items: IndexMap<String, u32>,
    /// Upgrades owned at the end, with their level.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub upgrades: IndexMap<String, u32>,
    /// Params that the policy replaces, with the value it uses.
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(default)]
    pub overrides: IndexMap<String, f64>,
    /// The first 200 choices and table changes, in order.
    pub events: Vec<Event>,
    /// Number of later events that were left out.
    #[serde(skip_serializing_if = "is_zero")]
    #[schemars(default)]
    pub events_omitted: usize,
    /// Values over time.
    pub samples: Samples,
}

/// Something that happened during a run.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// A table moved to another row.
    Table {
        /// Time of the change.
        t: f64,
        /// Table name.
        table: String,
        /// New row, counted from 0.
        row: usize,
    },
    /// The bot chose an item.
    Offer {
        /// Time of the offer.
        t: f64,
        /// Rule that made the offer.
        rule: String,
        /// Items on offer.
        options: Vec<String>,
        /// Item the bot took.
        picked: String,
    },
    /// The bot bought a tier in the shop.
    Purchase {
        /// Time of the purchase.
        t: f64,
        /// Rule that opened the shop.
        rule: String,
        /// Upgrade that was bought.
        upgrade: String,
        /// Level after the purchase.
        level: u32,
        /// Price that was paid.
        cost: f64,
    },
}

/// Stats, state and derived values at up to 20 evenly spaced steps.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Samples {
    /// Column names. The first is `t`.
    pub columns: Vec<String>,
    /// One row per sampled step.
    pub rows: Vec<Vec<f64>>,
}

/// Replays one run and records what happened.
///
/// # Errors
/// Fails on an unknown policy or if a calculation in the run fails.
pub fn inspect(
    model: &Model,
    seed: u64,
    run: u64,
    policy: Option<&str>,
) -> Result<Trace, SimError> {
    let policy = policy_index(model, policy)?;
    let program = model.program_for(policy);
    let purposes = Purposes::new(program);
    let mut runner = Runner::new(program, &purposes, policy, seed);
    let mut metrics = vec![0.0; program.metrics.len()];
    let explain = |failure: super::run::Failure| failure.explain(program, run, seed);
    // The first pass finds the length of the run, so that the second can store
    // only the steps that are shown.
    let length = runner.run(run, &mut metrics).map_err(explain)?.step;
    let kept = length.min(MAX_SAMPLES);
    let nth_step = |i: u32| (u64::from(length) * u64::from(i) / u64::from(kept)) as u32;

    let slots = sampled_slots(program);
    let mut rows: Vec<Vec<f64>> = Vec::new();
    let mut step = 0;
    runner.log = Some(Vec::new());
    let ending = runner
        .run_with(run, &mut metrics, |values| {
            step += 1;
            if step == nth_step(rows.len() as u32 + 1) {
                let row = slots.iter().map(|s| crate::report::round(values[*s]));
                rows.push(row.collect());
            }
        })
        .map_err(explain)?;
    let log = runner.log.take().unwrap_or_default();

    let names = model.metrics().map(String::from);
    let upgrades = program.shop.upgrades.iter().zip(runner.levels());
    let owned = program.items.iter().zip(runner.stacks());
    Ok(Trace {
        model_hash: model.hash().into(),
        seed,
        run,
        policy: program.policies[policy].name.clone(),
        outcome: program.outcomes[ending.outcome].clone(),
        time: f64::from(ending.step) * program.step,
        metrics: names.zip(metrics).collect(),
        items: owned
            .filter(|(_, stacks)| **stacks > 0)
            .map(|(item, stacks)| (item.name.clone(), *stacks))
            .collect(),
        upgrades: upgrades
            .filter(|(_, level)| *level > 0)
            .map(|(upgrade, level)| (upgrade.name.clone(), level))
            .collect(),
        overrides: model.overrides(&program.policies[policy].name),
        events_omitted: log.len().saturating_sub(MAX_EVENTS),
        events: log
            .into_iter()
            .take(MAX_EVENTS)
            .map(|moment| event(program, moment))
            .collect(),
        samples: Samples {
            columns: slots
                .iter()
                .map(|s| program.slot_names[*s].clone())
                .collect(),
            rows,
        },
    })
}

/// Time, stats, state and derived values. Table columns are left out because
/// they can be looked up in the model.
fn sampled_slots(program: &Program) -> Vec<usize> {
    let stats = program.stats.iter().map(|(slot, _)| *slot);
    let state = program.state.iter().map(|(slot, _)| *slot);
    let derived = program.derived.iter().map(|d| d.slot);
    [0].into_iter()
        .chain(stats)
        .chain(state)
        .chain(derived)
        .collect()
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

fn event(program: &Program, moment: Moment) -> Event {
    let item = |i: usize| program.items[i].name.clone();
    match moment {
        Moment::Row { step, table, row } => Event::Table {
            t: f64::from(step) * program.step,
            table: program.tables[table].name.clone(),
            row,
        },
        Moment::Offer {
            step,
            rule,
            options,
            picked,
        } => Event::Offer {
            t: f64::from(step) * program.step,
            rule: program.rules[rule].id.clone(),
            options: options.into_iter().map(item).collect(),
            picked: item(picked),
        },
        Moment::Purchase {
            step,
            rule,
            upgrade,
            level,
            cost,
        } => Event::Purchase {
            t: f64::from(step) * program.step,
            rule: program.rules[rule].id.clone(),
            upgrade: program.shop.upgrades[upgrade].name.clone(),
            level,
            cost,
        },
    }
}
