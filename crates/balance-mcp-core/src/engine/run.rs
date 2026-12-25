//! One simulated run.

use super::SimError;
use super::rng::{Stream, purpose, weighted};
use super::shop::Purchases;
use crate::expr::{Code, MathFault, STACK};
use crate::model::{Action, Aggregate, Mode, Offer, Program};

/// Where in the model a calculation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Stat(usize),
    State(usize),
    Derived(usize),
    Rule(usize),
    Policy(usize),
    Metric(usize),
}

impl Place {
    pub fn pointer(self, program: &Program) -> String {
        let slot = |i: usize| crate::model::escape(&program.slot_names[i]);
        match self {
            Place::Stat(i) => format!("/stats/{}", slot(program.stats[i].0)),
            Place::State(i) => format!("/state/{}", slot(program.state[i].0)),
            Place::Derived(i) => format!("/derived/{}", slot(program.derived[i].slot)),
            Place::Rule(i) => format!("/rules/{i} ('{}')", program.rules[i].id),
            Place::Policy(i) => format!("/policies/{}", program.policies[i].name),
            Place::Metric(i) => format!("/metrics/{}", program.metrics[i].name),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Failure {
    pub fault: MathFault,
    pub place: Place,
    pub step: u32,
}

impl Failure {
    pub fn explain(self, program: &Program, run: u64, seed: u64) -> SimError {
        SimError::Fault {
            fault: self.fault,
            place: self.place.pointer(program),
            step: self.step,
            run,
            seed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ending {
    pub outcome: usize,
    pub step: u32,
    /// Whether an `end` rule stopped the run, rather than the clock.
    pub ended: bool,
}

pub(super) type Step<T = ()> = Result<T, (MathFault, Place)>;

/// Stream purposes, computed once per batch.
pub(super) struct Purposes {
    policy: u64,
    pub shop: u64,
    /// Per rule: the `chance` stream and the `offer` stream.
    rules: Vec<(u64, u64)>,
}

impl Purposes {
    pub fn new(program: &Program) -> Self {
        let rules = program.rules.iter();
        Self {
            policy: purpose("policy", ""),
            shop: purpose("shop", ""),
            rules: rules
                .map(|r| (purpose("chance", &r.id), purpose("offer", &r.id)))
                .collect(),
        }
    }
}

/// Something worth showing when a single run is inspected.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Moment {
    Row {
        step: u32,
        table: usize,
        row: usize,
    },
    Offer {
        step: u32,
        rule: usize,
        options: Vec<usize>,
        picked: usize,
    },
    Purchase {
        step: u32,
        rule: usize,
        upgrade: usize,
        /// Level after the purchase.
        level: u32,
        cost: f64,
    },
}

/// Reusable working memory. Unless a log is kept, nothing is allocated while a run is in progress.
pub(super) struct Runner<'p> {
    pub(super) program: &'p Program,
    pub(super) purposes: &'p Purposes,
    pub(super) policy: usize,
    banned: Option<usize>,
    pub(super) values: Vec<f64>,
    stack: [f64; STACK],
    stacks: Vec<u32>,
    rows: Vec<usize>,
    weights: Vec<f64>,
    options: Vec<usize>,
    chances: Vec<Option<Stream>>,
    offers: Vec<Option<Stream>>,
    choices: Option<Stream>,
    pub(super) purchases: Purchases,
    pub(super) seed: u64,
    pub(super) run: u64,
    /// Filled only when a single run is inspected.
    pub log: Option<Vec<Moment>>,
}

impl<'p> Runner<'p> {
    pub fn new(program: &'p Program, purposes: &'p Purposes, policy: usize, seed: u64) -> Self {
        Self {
            program,
            purposes,
            policy,
            banned: None,
            values: vec![0.0; program.slot_count],
            stack: [0.0; STACK],
            stacks: vec![0; program.items.len()],
            rows: vec![0; program.tables.len()],
            weights: vec![0.0; program.items.len()],
            options: Vec::with_capacity(program.items.len()),
            chances: vec![None; program.rules.len()],
            offers: vec![None; program.rules.len()],
            choices: None,
            purchases: Purchases::new(program),
            seed,
            run: 0,
            log: None,
        }
    }

    /// Makes the bot refuse an item.
    pub fn without(mut self, banned: Option<usize>) -> Self {
        self.banned = banned;
        self
    }

    /// Simulates one run and writes one value per metric.
    pub fn run(&mut self, run: u64, metrics: &mut [f64]) -> Result<Ending, Failure> {
        self.run_with(run, metrics, |_| {})
    }

    /// Like [`Self::run`], calling `each` with all values after every step.
    pub fn run_with(
        &mut self,
        run: u64,
        metrics: &mut [f64],
        mut each: impl FnMut(&[f64]),
    ) -> Result<Ending, Failure> {
        self.run = run;
        let program = self.program;
        self.reset().map_err(|e| failure(e, 0))?;
        let mut step = 0;
        let mut ended = None;
        while step < program.max_steps && ended.is_none() {
            step += 1;
            ended = self
                .step(step)
                .and_then(|ended| self.observe(step, metrics).map(|()| ended))
                .map_err(|e| failure(e, step))?;
            each(&self.values);
        }
        self.finish(step, metrics).map_err(|e| failure(e, step))?;
        Ok(Ending {
            outcome: ended.unwrap_or(program.timeout_outcome),
            step,
            ended: ended.is_some(),
        })
    }

    /// Stacks owned of each item.
    pub fn stacks(&self) -> &[u32] {
        &self.stacks
    }

    /// Step at which each upgrade reached its last tier, or 0.
    pub fn maxed_at(&self) -> &[u32] {
        &self.purchases.maxed_at
    }

    /// Tiers owned of each upgrade.
    pub fn levels(&self) -> impl Iterator<Item = u32> {
        (0..self.program.shop.upgrades.len()).map(|i| self.level(i))
    }

    pub(super) fn eval(&mut self, code: &Code, place: Place) -> Step<f64> {
        code.eval(&self.values, &mut self.stack)
            .map_err(|fault| (fault, place))
    }

    fn reset(&mut self) -> Step {
        self.values.fill(0.0);
        self.stacks.fill(0);
        self.chances.fill(None);
        self.offers.fill(None);
        self.choices = None;
        self.purchases.reset();
        self.refresh_stats()?;
        for (i, (slot, code)) in self.program.state.iter().enumerate() {
            self.values[*slot] = self.eval(code, Place::State(i))?;
        }
        for i in 0..self.program.tables.len() {
            self.load_row(i, 0);
        }
        // Step 1 only refreshes what depends on time, so the rest is computed
        // here, at the time of step 1.
        self.values[0] = self.program.step;
        for i in 0..self.program.derived.len() {
            self.refresh_one(i)?;
        }
        Ok(())
    }

    fn step(&mut self, step: u32) -> Step<Option<usize>> {
        let program = self.program;
        self.values[0] = f64::from(step) * program.step;
        let mut moved = false;
        for (i, table) in program.tables.iter().enumerate() {
            let mut row = self.rows[i];
            while table.starts.get(row + 1).is_some_and(|s| *s <= step) {
                row += 1;
            }
            if row != self.rows[i] {
                self.load_row(i, row);
                moved = true;
                if let Some(log) = &mut self.log {
                    log.push(Moment::Row {
                        step,
                        table: i,
                        row,
                    });
                }
            }
        }
        self.refresh(if moved {
            &program.after_tables
        } else {
            &program.after_time
        })?;
        for (i, rule) in program.rules.iter().enumerate() {
            let place = Place::Rule(i);
            if !step.is_multiple_of(rule.every) {
                continue;
            }
            if let Some(when) = &rule.when
                && self.eval(when, place)? == 0.0
            {
                continue;
            }
            if let Some(chance) = &rule.chance {
                let probability = self.eval(&chance.probability, place)?;
                let (seed, run) = (self.seed, self.run);
                let stream = self.chances[chance.stream]
                    .get_or_insert_with(|| Stream::new(seed, run, self.purposes.rules[i].0));
                if stream.unit() >= probability {
                    continue;
                }
            }
            let mut ended = None;
            for action in &rule.actions {
                match action {
                    Action::Set(slot, code) => self.values[*slot] = self.eval(code, place)?,
                    Action::Add(slot, code) => {
                        let sum = self.values[*slot] + self.eval(code, place)?;
                        if !sum.is_finite() {
                            return Err((MathFault::NotFinite, place));
                        }
                        self.values[*slot] = sum;
                    }
                    Action::Offer(offer) => self.offer(offer, step)?,
                    Action::Shop => self.visit(i, step)?,
                    Action::End(outcome) => {
                        ended = Some(*outcome);
                        break;
                    }
                }
            }
            self.refresh(&rule.refresh)?;
            if ended.is_some() {
                return Ok(ended);
            }
        }
        Ok(None)
    }

    fn load_row(&mut self, index: usize, row: usize) {
        let table = &self.program.tables[index];
        self.rows[index] = row;
        let cells = &table.cells[row * table.columns..][..table.columns];
        self.values[table.first_slot..][..table.columns].copy_from_slice(cells);
    }

    pub(super) fn refresh(&mut self, derived: &[usize]) -> Step {
        derived.iter().try_for_each(|i| self.refresh_one(*i))
    }

    fn refresh_one(&mut self, index: usize) -> Step {
        let derived = &self.program.derived[index];
        self.values[derived.slot] = self.eval(&derived.code, Place::Derived(index))?;
        Ok(())
    }

    /// `(base + sum of flat) * (1 + sum of percent) * product of multiply`.
    pub(super) fn refresh_stats(&mut self) -> Step {
        let mut modifiers = self.program.modifiers.iter().peekable();
        let mut effects = self.program.shop.effects.iter().peekable();
        for (i, (slot, code)) in self.program.stats.iter().enumerate() {
            let base = self.eval(code, Place::Stat(i))?;
            let (mut flat, mut percent, mut product) = (0.0, 0.0, 1.0);
            while let Some(m) = modifiers.next_if(|m| m.stat == i) {
                let stacks = self.stacks[m.item];
                match m.mode {
                    Mode::Flat => flat += m.value * f64::from(stacks),
                    Mode::Percent => percent += m.value * f64::from(stacks),
                    Mode::Multiply => (0..stacks).for_each(|_| product *= m.value),
                }
            }
            while let Some(e) = effects.next_if(|e| e.stat == i) {
                let level = self.level(e.upgrade) as usize;
                let Some(value) = level.checked_sub(1).and_then(|tier| e.values.get(tier)) else {
                    continue;
                };
                match e.mode {
                    Mode::Flat => flat += value,
                    Mode::Percent => percent += value,
                    Mode::Multiply => product *= value,
                }
            }
            let value = (base + flat) * (1.0 + percent) * product;
            if !value.is_finite() {
                return Err((MathFault::NotFinite, Place::Stat(i)));
            }
            self.values[*slot] = value;
        }
        Ok(())
    }

    fn offer(&mut self, offer: &Offer, step: u32) -> Step {
        self.draw(offer);
        let Some(first) = self.options.first().copied() else {
            return Ok(());
        };
        let picked = match &self.program.policies[self.policy].maximize {
            None => {
                let (seed, run, purpose) = (self.seed, self.run, self.purposes.policy);
                let stream = self
                    .choices
                    .get_or_insert_with(|| Stream::new(seed, run, purpose));
                self.options[stream.index(self.options.len())]
            }
            Some(goal) => {
                let mut best = (first, f64::NEG_INFINITY);
                for i in 0..self.options.len() {
                    let option = self.options[i];
                    self.stacks[option] += 1;
                    let score = self.score(goal);
                    self.stacks[option] -= 1;
                    let score = score?;
                    if score > best.1 {
                        best = (option, score);
                    }
                }
                best.0
            }
        };
        if let Some(log) = &mut self.log {
            log.push(Moment::Offer {
                step,
                rule: offer.stream,
                options: self.options.clone(),
                picked,
            });
        }
        self.stacks[picked] += 1;
        self.refresh_stats()?;
        // Scoring left derived values as they would be with the last option.
        self.refresh(&self.program.after_stats)
    }

    /// Value of the policy's goal as if the current stacks were owned.
    fn score(&mut self, goal: &Code) -> Step<f64> {
        self.refresh_stats()?;
        self.refresh(&self.program.after_stats)?;
        self.eval(goal, Place::Policy(self.policy))
    }

    /// Fills `options` with distinct items, drawn by weight.
    fn draw(&mut self, offer: &Offer) {
        self.options.clear();
        for (i, item) in self.program.items.iter().enumerate() {
            let available = self.stacks[i] < item.max_stacks;
            self.weights[i] = if available { item.weight } else { 0.0 };
        }
        let (seed, run) = (self.seed, self.run);
        let stream = self.offers[offer.stream]
            .get_or_insert_with(|| Stream::new(seed, run, self.purposes.rules[offer.stream].1));
        for _ in 0..offer.count {
            let total: f64 = self.weights.iter().sum();
            if total <= 0.0 {
                break;
            }
            let Some(i) = weighted(stream, &self.weights, total) else {
                break;
            };
            self.weights[i] = 0.0;
            self.options.push(i);
        }
        if self.banned.is_some() {
            self.options.retain(|option| Some(*option) != self.banned);
        }
    }

    fn observe(&mut self, step: u32, metrics: &mut [f64]) -> Step {
        for (i, metric) in self.program.metrics.iter().enumerate() {
            if metric.aggregate == Aggregate::Last {
                continue;
            }
            let value = self.eval(&metric.code, Place::Metric(i))?;
            let total = &mut metrics[i];
            *total = match metric.aggregate {
                _ if step == 1 => value,
                Aggregate::Max => total.max(value),
                Aggregate::Min => total.min(value),
                Aggregate::Sum | Aggregate::Mean => *total + value,
                Aggregate::Last => value,
            };
        }
        Ok(())
    }

    fn finish(&mut self, steps: u32, metrics: &mut [f64]) -> Step {
        for (i, metric) in self.program.metrics.iter().enumerate() {
            match metric.aggregate {
                Aggregate::Last => metrics[i] = self.eval(&metric.code, Place::Metric(i))?,
                Aggregate::Mean => metrics[i] /= f64::from(steps),
                _ => {}
            }
            if !metrics[i].is_finite() {
                return Err((MathFault::NotFinite, Place::Metric(i)));
            }
        }
        Ok(())
    }
}

fn failure((fault, place): (MathFault, Place), step: u32) -> Failure {
    Failure { fault, place, step }
}
