//! The shop section and the buying strategies of player profiles.

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;

use super::{Mode, Number};
use crate::expr::Code;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct UpgradeFile {
    /// State value that pays for it.
    pub currency: String,
    /// Price of each tier, from the first to the last.
    pub costs: Vec<Number>,
    /// What owning it changes.
    #[serde(default)]
    pub effects: Vec<UpgradeEffectFile>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct UpgradeEffectFile {
    pub stat: String,
    pub mode: Mode,
    /// Total effect at each tier, not what the tier adds to the one before.
    pub values: Vec<Number>,
}

/// One phase of a player's buying strategy.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(tag = "pick", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum StageFile {
    /// Always the cheapest next tier.
    Cheapest {
        /// The stage ends when all of these are reached. Without it, the stage
        /// lasts until nothing is left to buy.
        #[serde(default)]
        until: Vec<GoalFile>,
        /// Highest level to buy of an upgrade during this stage.
        #[serde(default)]
        limits: IndexMap<String, u32>,
        /// Wait for the cheapest even if something in another currency is affordable.
        #[serde(default = "yes")]
        save: bool,
    },
    /// One goal after the other.
    Focus {
        /// Upgrades and the level to reach, in order.
        goals: Vec<GoalFile>,
        /// Highest level to buy of an upgrade during this stage.
        #[serde(default)]
        limits: IndexMap<String, u32>,
        /// Save for the goal. If false, buy the cheapest affordable tier meanwhile.
        #[serde(default = "yes")]
        save: bool,
    },
    /// A weighted random choice.
    Mix {
        /// How often each upgrade is chosen, relative to the others.
        weights: IndexMap<String, f64>,
        /// Weight that all other upgrades share equally.
        #[serde(default)]
        others: f64,
        /// The stage ends when all of these are reached. Without it, the stage
        /// lasts until nothing it wants is left to buy.
        #[serde(default)]
        until: Vec<GoalFile>,
        /// Highest level to buy of an upgrade during this stage.
        #[serde(default)]
        limits: IndexMap<String, u32>,
        /// Save for the upgrade that was drawn. If false, draw only from what is
        /// affordable.
        #[serde(default = "yes")]
        save: bool,
    },
}

fn yes() -> bool {
    true
}

/// An upgrade and the level to reach.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct GoalFile {
    pub upgrade: String,
    pub level: LevelFile,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "a level must be a whole number or \"max\"")]
#[schemars(inline)]
pub(super) enum LevelFile {
    Number(u32),
    Word(MaxWord),
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
pub(super) enum MaxWord {
    Max,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Shop {
    pub upgrades: Vec<Upgrade>,
    /// Sorted by stat, in the order stats are declared.
    pub effects: Vec<UpgradeEffect>,
    /// Derived values to recompute after a purchase.
    pub after_purchase: Vec<usize>,
}

#[derive(Debug, Clone)]
pub(crate) struct Upgrade {
    pub name: String,
    /// Slot of the owned level.
    pub level: usize,
    /// Slot of the state value that pays for it.
    pub currency: usize,
    /// Never empty in a valid model.
    pub costs: Vec<f64>,
}

#[derive(Debug, Clone)]
pub(crate) struct UpgradeEffect {
    pub stat: usize,
    pub upgrade: usize,
    pub mode: Mode,
    /// Total effect at level 1, 2 and so on.
    pub values: Vec<f64>,
}

/// How the simulated player behaves.
#[derive(Debug, Clone)]
pub(crate) struct Policy {
    pub name: String,
    pub maximize: Option<Code>,
    /// Params that this policy replaces, with their value.
    pub overrides: Vec<(String, f64)>,
    /// Buying strategy. `None` if the policy has none of its own.
    pub buy: Option<Vec<Stage>>,
}

#[derive(Debug, Clone)]
pub(crate) struct Stage {
    pub pick: Pick,
    /// Ends the stage when all are reached. Empty: when nothing is left to buy.
    pub until: Vec<Goal>,
    /// Highest level to buy, per upgrade.
    pub limits: Vec<u32>,
    pub save: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum Pick {
    Cheapest,
    /// Works through [`Stage::until`] in order.
    Focus,
    /// A weight per upgrade; `None` for those that share `others`.
    Mix {
        weights: Vec<Option<f64>>,
        others: f64,
    },
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Goal {
    pub upgrade: usize,
    pub level: u32,
}
