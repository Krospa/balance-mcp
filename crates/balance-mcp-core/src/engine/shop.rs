//! What the player buys when a rule opens the shop.

use super::rng::Stream;
use super::run::{Moment, Place, Runner, Step};
use crate::expr::Code;
use crate::model::{Pick, Program, Stage, Upgrade};

/// Working memory for purchases.
pub(super) struct Purchases {
    /// Stage of the buying strategy that the player is in.
    stage: usize,
    /// Upgrade that the player drew and is saving for.
    wish: Option<usize>,
    weights: Vec<f64>,
    choices: Option<Stream>,
    /// Step at which each upgrade reached its last tier, or 0.
    pub maxed_at: Vec<u32>,
}

impl Purchases {
    pub fn new(program: &Program) -> Self {
        let count = program.shop.upgrades.len();
        Self {
            stage: 0,
            wish: None,
            weights: vec![0.0; count],
            choices: None,
            maxed_at: vec![0; count],
        }
    }

    pub fn reset(&mut self) {
        self.stage = 0;
        self.wish = None;
        self.choices = None;
        self.maxed_at.fill(0);
    }
}

/// What to do next in the shop.
enum Next {
    Buy(usize),
    Leave,
}

impl<'p> Runner<'p> {
    /// Buys one tier after another until the policy wants nothing it can pay for.
    /// Ends after at most as many purchases as there are tiers.
    pub(super) fn visit(&mut self, rule: usize, step: u32) -> Step {
        let program = self.program;
        let policy = &program.policies[self.policy];
        loop {
            let next = match (&policy.buy, &policy.maximize) {
                (Some(stages), _) => self.follow(stages),
                (None, Some(goal)) => self.best_purchase(goal)?,
                (None, None) => {
                    self.weigh(|runner, i| f64::from(u8::from(runner.affordable(i))));
                    self.draw_upgrade().map_or(Next::Leave, Next::Buy)
                }
            };
            let Next::Buy(index) = next else { break };
            let cost = self.cost(index).unwrap_or(0.0);
            let upgrade = &program.shop.upgrades[index];
            self.values[upgrade.currency] -= cost;
            self.values[upgrade.level] += 1.0;
            let level = self.level(index);
            if level as usize == upgrade.costs.len() {
                self.purchases.maxed_at[index] = step;
            }
            if let Some(log) = &mut self.log {
                log.push(Moment::Purchase {
                    step,
                    rule,
                    upgrade: index,
                    level,
                    cost,
                });
            }
        }
        self.refresh_after_purchase()
    }

    fn refresh_after_purchase(&mut self) -> Step {
        self.refresh_stats()?;
        self.refresh(&self.program.shop.after_purchase)
    }

    fn upgrade(&self, index: usize) -> &'p Upgrade {
        &self.program.shop.upgrades[index]
    }

    /// Tiers owned of an upgrade.
    pub(super) fn level(&self, index: usize) -> u32 {
        self.values[self.upgrade(index).level] as u32
    }

    /// Price of the next tier. `None` at the last one.
    fn cost(&self, index: usize) -> Option<f64> {
        let costs = &self.upgrade(index).costs;
        costs.get(self.level(index) as usize).copied()
    }

    fn affordable(&self, index: usize) -> bool {
        let purse = self.values[self.upgrade(index).currency];
        self.cost(index).is_some_and(|cost| cost <= purse)
    }

    /// The affordable tier that raises the goal most, or nothing if none does.
    fn best_purchase(&mut self, goal: &Code) -> Step<Next> {
        self.refresh_after_purchase()?;
        let place = Place::Policy(self.policy);
        let mut best = (Next::Leave, self.eval(goal, place)?);
        for i in 0..self.program.shop.upgrades.len() {
            if !self.affordable(i) {
                continue;
            }
            let upgrade = self.upgrade(i);
            let (purse, level) = (self.values[upgrade.currency], self.values[upgrade.level]);
            self.values[upgrade.currency] = purse - self.cost(i).unwrap_or(0.0);
            self.values[upgrade.level] = level + 1.0;
            self.refresh_after_purchase()?;
            let score = self.eval(goal, place)?;
            // Put back rather than added back, so that no rounding is left over.
            self.values[upgrade.currency] = purse;
            self.values[upgrade.level] = level;
            if score > best.1 {
                best = (Next::Buy(i), score);
            }
        }
        Ok(best.0)
    }

    fn follow(&mut self, stages: &[Stage]) -> Next {
        while let Some(stage) = stages.get(self.purchases.stage) {
            if !self.is_over(stage) {
                return self.pick(stage);
            }
            self.purchases.stage += 1;
            self.purchases.wish = None;
        }
        Next::Leave
    }

    /// Whether the goals are reached or nothing that the stage wants is left.
    fn is_over(&self, stage: &Stage) -> bool {
        let reached = |g: &crate::model::Goal| self.level(g.upgrade) >= g.level;
        let mut upgrades = 0..self.program.shop.upgrades.len();
        (!stage.until.is_empty() && stage.until.iter().all(reached))
            || !upgrades.any(|i| self.wanted(stage, i))
    }

    fn wanted(&self, stage: &Stage, index: usize) -> bool {
        let has_weight = match &stage.pick {
            Pick::Mix { weights, others } => weights[index].unwrap_or(*others) > 0.0,
            Pick::Cheapest | Pick::Focus => true,
        };
        has_weight && self.level(index) < stage.limits[index]
    }

    fn pick(&mut self, stage: &Stage) -> Next {
        let target = match &stage.pick {
            Pick::Cheapest => self.cheapest(stage, false),
            Pick::Focus => {
                let mut goals = stage.until.iter();
                goals
                    .find(|g| self.level(g.upgrade) < g.level)
                    .map(|g| g.upgrade)
            }
            Pick::Mix { weights, others } => {
                let wish = self.purchases.wish.take();
                wish.or_else(|| self.mix(stage, weights, *others))
            }
        };
        match target {
            Some(i) if self.affordable(i) => Next::Buy(i),
            Some(i) if stage.save => {
                if matches!(stage.pick, Pick::Mix { .. }) {
                    self.purchases.wish = Some(i);
                }
                Next::Leave
            }
            Some(_) => self.cheapest(stage, true).map_or(Next::Leave, Next::Buy),
            None => Next::Leave,
        }
    }

    /// The first of the cheapest tiers that the stage wants.
    fn cheapest(&self, stage: &Stage, only_affordable: bool) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for i in 0..self.program.shop.upgrades.len() {
            if !self.wanted(stage, i) || (only_affordable && !self.affordable(i)) {
                continue;
            }
            if let Some(cost) = self.cost(i)
                && best.is_none_or(|(_, lowest)| cost < lowest)
            {
                best = Some((i, cost));
            }
        }
        best.map(|(i, _)| i)
    }

    /// Draws by weight. A player who does not save draws only from what is affordable.
    fn mix(&mut self, stage: &Stage, weights: &[Option<f64>], others: f64) -> Option<usize> {
        let open = |r: &Self, i| r.wanted(stage, i) && (stage.save || r.affordable(i));
        let unnamed = (0..weights.len()).filter(|i| weights[*i].is_none() && open(self, *i));
        let share = others / unnamed.count().max(1) as f64;
        self.weigh(|r, i| {
            if open(r, i) {
                weights[i].unwrap_or(share)
            } else {
                0.0
            }
        });
        self.draw_upgrade()
    }

    fn weigh(&mut self, weight: impl Fn(&Self, usize) -> f64) {
        for i in 0..self.purchases.weights.len() {
            self.purchases.weights[i] = weight(self, i);
        }
    }

    /// Draws an upgrade by the weights that were just set.
    fn draw_upgrade(&mut self) -> Option<usize> {
        let (seed, run, purpose) = (self.seed, self.run, self.purposes.shop);
        let purchases = &mut self.purchases;
        let total: f64 = purchases.weights.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let stream = purchases
            .choices
            .get_or_insert_with(|| Stream::new(seed, run, purpose));
        super::rng::weighted(stream, &purchases.weights, total)
    }
}
