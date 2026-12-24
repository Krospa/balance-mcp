use super::stats::{Interval, Sorted, paired_difference, wilson};
use super::targets::{TargetResult, Verdict, judge, worst};
use crate::engine::{Batch, Budget, Settings, SimError};
use crate::model::{Measure, Model, Quantity, Target};

/// A batch together with everything needed to check the model's targets.
pub(crate) struct Sample {
    pub batch: Batch,
    /// Every metric in model order.
    pub sorted: Vec<Sorted>,
    /// For each item that was ever taken, the same runs with it banned. Filled
    /// only if a target needs it.
    without: Vec<(usize, Batch)>,
}

impl Sample {
    pub fn take(model: &Model, settings: &Settings, budget: &Budget) -> Result<Self, SimError> {
        let batch = budget.simulate(model, settings)?;
        let needs_items = |t: &Target| matches!(t.measure, Measure::ItemImpact(_));
        let without = if model.targets().iter().any(needs_items) {
            ablate(model, settings, budget, &batch)?
        } else {
            Vec::new()
        };
        Ok(Self {
            sorted: (0..model.program.metrics.len())
                .map(|i| Sorted::new(&batch, i))
                .collect(),
            batch,
            without,
        })
    }

    /// Checks one of the model's targets.
    pub fn check(&self, target: &Target) -> TargetResult {
        let runs = self.batch.runs();
        let one = |interval| judge(target, interval, runs);
        match target.measure {
            Measure::OutcomeShare(outcome) => {
                let outcomes = self.batch.outcomes.iter();
                let hits = outcomes.filter(|o| **o as usize == outcome).count();
                one(Some(wilson(hits, runs)))
            }
            Measure::Metric(metric, quantity) => {
                let sorted = &self.sorted[metric];
                one(match quantity {
                    Quantity::Mean => Some(sorted.mean()),
                    Quantity::Percentile(p) => Some(sorted.percentile(p)),
                    Quantity::Ratio(a, b) => sorted.ratio(a, b),
                })
            }
            Measure::ItemImpact(metric) => {
                let results = self.without.iter().map(|(item, without)| TargetResult {
                    item: Some(*item),
                    ..one(Some(impact(&self.batch, without, |b| {
                        b.metric(metric).collect()
                    })))
                });
                worst(target, results).unwrap_or_else(|| one(None))
            }
        }
    }

    /// Checks every target. `None` if the model has none.
    pub fn verdict(&self, model: &Model) -> Option<Verdict> {
        Verdict::overall(model.targets().iter().map(|t| self.check(t).verdict))
    }
}

/// Repeats a batch once per item that was ever taken, with that item banned.
pub(crate) fn ablate(
    model: &Model,
    settings: &Settings,
    budget: &Budget,
    batch: &Batch,
) -> Result<Vec<(usize, Batch)>, SimError> {
    let taken = batch.taken.iter().enumerate().filter(|(_, n)| **n > 0);
    taken
        .map(|(item, _)| Ok((item, budget.without(model, settings, Some(item))?)))
        .collect()
}

/// What having the item adds, compared with the bot's next best choice.
pub(crate) fn impact(
    with: &Batch,
    without: &Batch,
    values: impl Fn(&Batch) -> Vec<f64>,
) -> Interval {
    paired_difference(values(without), values(with))
}
