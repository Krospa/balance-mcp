//! The compiled form of a model that the engine runs.

use super::shop::{Policy, Shop};
use super::{Aggregate, Mode, Target};
use crate::expr::Code;

/// Everything the engine needs, with names replaced by indices.
#[derive(Debug, Clone)]
pub(crate) struct Program {
    pub step: f64,
    pub unit: String,
    pub max_steps: u32,
    pub timeout_outcome: usize,
    /// Length of the value array. Slot 0 is the time `t`.
    pub slot_count: usize,
    pub slot_names: Vec<String>,
    pub stats: Vec<(usize, Code)>,
    pub state: Vec<(usize, Code)>,
    pub derived: Vec<DerivedRule>,
    pub tables: Vec<Table>,
    pub items: Vec<Item>,
    pub modifiers: Vec<Modifier>,
    pub shop: Shop,
    pub rules: Vec<Rule>,
    pub policies: Vec<Policy>,
    pub metrics: Vec<Metric>,
    pub outcomes: Vec<String>,
    pub targets: Vec<Target>,
    /// Derived values to recompute when only `t` changed.
    pub after_time: Vec<usize>,
    /// Derived values to recompute when `t` and any table changed.
    pub after_tables: Vec<usize>,
    /// Derived values to recompute when stats changed.
    pub after_stats: Vec<usize>,
}

#[derive(Debug, Clone)]
pub(crate) struct DerivedRule {
    pub slot: usize,
    pub code: Code,
}

#[derive(Debug, Clone)]
pub(crate) struct Table {
    pub name: String,
    pub first_slot: usize,
    pub columns: usize,
    /// First step at which each row applies.
    pub starts: Vec<u32>,
    /// Row-major cell values.
    pub cells: Vec<f64>,
}

#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub name: String,
    pub weight: f64,
    pub max_stacks: u32,
}

/// One item effect. Sorted by stat, in the order stats are declared.
#[derive(Debug, Clone)]
pub(crate) struct Modifier {
    pub stat: usize,
    pub item: usize,
    pub mode: Mode,
    pub value: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct Rule {
    pub id: String,
    pub every: u32,
    pub when: Option<Code>,
    pub chance: Option<Choice>,
    pub actions: Vec<Action>,
    /// Derived values to recompute after the rule.
    pub refresh: Vec<usize>,
}

/// A probability and the random stream that decides it.
#[derive(Debug, Clone)]
pub(crate) struct Choice {
    pub probability: Code,
    pub stream: usize,
}

#[derive(Debug, Clone)]
pub(crate) enum Action {
    Set(usize, Code),
    Add(usize, Code),
    Offer(Offer),
    Shop,
    End(usize),
}

#[derive(Debug, Clone)]
pub(crate) struct Offer {
    pub count: usize,
    pub stream: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct Metric {
    pub name: String,
    pub aggregate: Aggregate,
    pub code: Code,
}
