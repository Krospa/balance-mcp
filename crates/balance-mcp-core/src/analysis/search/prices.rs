//! Keeps the prices of an upgrade in order. A later tier that costs less than
//! the one before may meet the targets, but no designer would want it.

use super::Move;
use super::grid::Grid;
use crate::model::{Model, Upgrade, cost_path};

/// The prices of an upgrade that never fall from one tier to the next.
#[derive(Debug)]
pub(super) struct Rising {
    /// Current price of each tier, and the grid that changes it, if any does.
    tiers: Vec<(f64, Option<usize>)>,
}

impl Rising {
    /// Upgrades whose prices are in order now and could be brought out of it.
    pub fn all(model: &Model, grids: &[Grid]) -> Vec<Self> {
        let rises = |u: &&Upgrade| u.costs.is_sorted();
        let upgrades = model.program.shop.upgrades.iter().filter(rises);
        upgrades
            .map(|upgrade| {
                let grid = |tier| {
                    let path = cost_path(&upgrade.name, tier);
                    grids.iter().position(|g| g.path == path)
                };
                let costs = upgrade.costs.iter().enumerate();
                Self {
                    tiers: costs.map(|(tier, cost)| (*cost, grid(tier))).collect(),
                }
            })
            .filter(|rising| rising.tiers.iter().any(|(_, grid)| grid.is_some()))
            .collect()
    }

    /// Whether the prices are still in order after these moves.
    pub fn holds(&self, moves: &[Move], grids: &[Grid]) -> bool {
        let price = |(cost, grid): &(f64, Option<usize>)| {
            let moved = moves.iter().find(|m| Some(m.grid) == *grid);
            moved.map_or(*cost, |m| grids[m.grid].value(m.point))
        };
        self.tiers.iter().map(price).is_sorted()
    }
}
