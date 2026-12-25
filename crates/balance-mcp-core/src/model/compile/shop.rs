//! The shop, player profiles and their buying strategies.

use indexmap::IndexMap;

use super::super::shop::{
    Goal, GoalFile, LevelFile, Pick, Shop, Stage, StageFile, Upgrade, UpgradeEffect,
};
use super::{Compiler, unknown};
use crate::expr::Resolved;
use crate::model::escape;

const MAX_TIERS: usize = 10_000;

impl Compiler<'_> {
    pub(super) fn shop(&mut self) -> Shop {
        let file = self.file;
        let mut shop = Shop::default();
        if !file.shop.is_empty() && file.tables.contains_key("shop") {
            self.issue(
                "/tables/shop",
                "rename this table; 'shop.<name>' is the owned level of an upgrade",
            );
        }
        for (index, (name, upgrade)) in file.shop.iter().enumerate() {
            let at = format!("/shop/{}", escape(name));
            self.identifier(name, &at);
            let full = format!("shop.{name}");
            let level = self.slot(full.clone());
            self.names.insert(full, Resolved::Slot(level));
            let currency = self.state_slot(&upgrade.currency, &format!("{at}/currency"));
            let tiers = upgrade.costs.len();
            if !(1..=MAX_TIERS).contains(&tiers) {
                self.issue(
                    format!("{at}/costs"),
                    format!("needs from 1 to {MAX_TIERS} prices, one per tier"),
                );
            }
            for (i, cost) in upgrade.costs.iter().enumerate() {
                let at = format!("{at}/costs/{i}");
                self.number(cost, &at);
                if cost.value < 0.0 {
                    self.issue(at, "must not be negative");
                }
            }
            for (i, effect) in upgrade.effects.iter().enumerate() {
                let at = format!("{at}/effects/{i}");
                for (tier, value) in effect.values.iter().enumerate() {
                    self.number(value, &format!("{at}/values/{tier}"));
                }
                if effect.values.len() != tiers {
                    self.issue(
                        format!("{at}/values"),
                        format!(
                            "has {} values for {tiers} costs; give the total effect at each tier",
                            effect.values.len()
                        ),
                    );
                }
                let Some(stat) = file.stats.get_index_of(&effect.stat) else {
                    let known = file.stats.keys().map(String::as_str);
                    let message = unknown("stat", &effect.stat, known);
                    self.issue(format!("{at}/stat"), message);
                    continue;
                };
                shop.effects.push(UpgradeEffect {
                    stat,
                    upgrade: index,
                    mode: effect.mode,
                    values: effect.values.iter().map(|n| n.value).collect(),
                });
            }
            shop.upgrades.push(Upgrade {
                name: name.clone(),
                level,
                currency: currency.unwrap_or(0),
                costs: upgrade.costs.iter().map(|n| n.value).collect(),
            });
        }
        shop.effects.sort_by_key(|e| e.stat);
        shop
    }

    /// Checks the params that a policy replaces.
    pub(super) fn overrides(
        &mut self,
        params: &IndexMap<String, f64>,
        at: &str,
    ) -> Vec<(String, f64)> {
        let file = self.file;
        for (name, value) in params {
            let at = format!("{at}/{}", escape(name));
            let Some(param) = file.params.get(name) else {
                let known = file.params.keys().map(String::as_str);
                self.issue(at, unknown("param", name, known));
                continue;
            };
            if let Some([low, high]) = param.tuning.as_ref().and_then(|t| t.bounds)
                && !(low..=high).contains(value)
            {
                self.issue(
                    at,
                    format!("{value} is outside the bounds [{low}, {high}] of '{name}'"),
                );
            }
        }
        params.iter().map(|(n, v)| (n.clone(), *v)).collect()
    }

    pub(super) fn stages(&mut self, stages: &[StageFile], at: &str) -> Vec<Stage> {
        if self.file.shop.is_empty() {
            self.issue(at, "a buying strategy needs at least one entry in 'shop'");
            return Vec::new();
        }
        if stages.is_empty() {
            self.issue(at, "needs at least one stage");
        }
        let each = stages.iter().enumerate();
        each.map(|(i, stage)| self.stage(stage, &format!("{at}/{i}")))
            .collect()
    }

    fn stage(&mut self, stage: &StageFile, at: &str) -> Stage {
        let (pick, goals, field, limits, save) = match stage {
            StageFile::Cheapest {
                until,
                limits,
                save,
            } => (Pick::Cheapest, until, "until", limits, save),
            StageFile::Focus {
                goals,
                limits,
                save,
            } => {
                if goals.is_empty() {
                    self.issue(format!("{at}/goals"), "needs at least one goal");
                }
                (Pick::Focus, goals, "goals", limits, save)
            }
            StageFile::Mix {
                weights,
                others,
                until,
                limits,
                save,
            } => {
                let pick = self.mix(weights, *others, at);
                (pick, until, "until", limits, save)
            }
        };
        let mut most: Vec<u32> = self.tiers().collect();
        for (name, limit) in limits {
            let at = format!("{at}/limits/{}", escape(name));
            if let Some(i) = self.upgrade(name, &at) {
                if *limit > most[i] {
                    self.issue(at, format!("'{name}' has only {} tiers", most[i]));
                }
                most[i] = most[i].min(*limit);
            }
        }
        let mut until = Vec::new();
        for (i, goal) in goals.iter().enumerate() {
            until.extend(self.goal(goal, &most, &format!("{at}/{field}/{i}")));
        }
        if let Pick::Mix { weights, others } = &pick {
            for (i, goal) in until.iter().enumerate() {
                if weights[goal.upgrade].unwrap_or(*others) == 0.0 {
                    self.issue(
                        format!("{at}/{field}/{i}"),
                        "is never reached, because this stage gives the upgrade no weight",
                    );
                }
            }
        }
        Stage {
            pick,
            until,
            limits: most,
            save: *save,
        }
    }

    fn mix(&mut self, named: &IndexMap<String, f64>, others: f64, at: &str) -> Pick {
        let mut weights = vec![None; self.file.shop.len()];
        for (name, weight) in named {
            let at = format!("{at}/weights/{}", escape(name));
            if let Some(i) = self.upgrade(name, &at) {
                weights[i] = Some(*weight);
            }
            if *weight < 0.0 {
                self.issue(at, "must not be negative");
            }
        }
        if others < 0.0 {
            self.issue(format!("{at}/others"), "must not be negative");
        }
        let total = named.values().sum::<f64>() + others;
        if total <= 0.0 || !total.is_finite() {
            self.issue(at, "the weights must add up to a finite number above 0");
        }
        Pick::Mix { weights, others }
    }

    fn goal(&mut self, goal: &GoalFile, limits: &[u32], at: &str) -> Option<Goal> {
        let upgrade = self.upgrade(&goal.upgrade, &format!("{at}/upgrade"))?;
        let tiers = self.tiers().nth(upgrade)?;
        let level = match goal.level {
            LevelFile::Number(level) => level,
            LevelFile::Word(_) => tiers,
        };
        let name = &goal.upgrade;
        if !(1..=tiers).contains(&level) {
            self.issue(
                format!("{at}/level"),
                format!("must be from 1 to {tiers}, the number of tiers of '{name}', or \"max\""),
            );
        } else if level > limits[upgrade] {
            self.issue(
                format!("{at}/level"),
                format!("is above this stage's limit of {}", limits[upgrade]),
            );
        }
        Some(Goal { upgrade, level })
    }

    fn upgrade(&mut self, name: &str, at: &str) -> Option<usize> {
        let shop = &self.file.shop;
        let found = shop.get_index_of(name);
        if found.is_none() {
            let message = unknown("upgrade", name, shop.keys().map(String::as_str));
            self.issue(at, message);
        }
        found
    }

    /// Number of tiers of each upgrade.
    fn tiers(&self) -> impl Iterator<Item = u32> {
        self.file.shop.values().map(|u| u.costs.len() as u32)
    }
}
