//! Policies, metrics and targets.

use std::collections::HashSet;

use super::super::program::Metric;
use super::super::shop::Policy;
use super::super::targets::{Measure, Quantity, Target, TargetFile};
use super::{Compiler, unknown};
use crate::model::escape;

impl Compiler<'_> {
    pub(super) fn policies(&mut self) -> Vec<Policy> {
        let file = self.file;
        if file.policies.is_empty() {
            return vec![Policy {
                name: "random".into(),
                maximize: None,
                overrides: Vec::new(),
                buy: None,
            }];
        }
        let mut out = Vec::new();
        for (name, policy) in &file.policies {
            let at = format!("/policies/{}", escape(name));
            self.identifier(name, &at);
            let maximize = policy
                .maximize
                .as_ref()
                .and_then(|s| self.expression(s, &format!("{at}/maximize")));
            let overrides = self.overrides(&policy.params, &format!("{at}/params"));
            let stages = policy.buy.as_deref();
            let buy = stages.map(|stages| self.stages(stages, &format!("{at}/buy")));
            out.push(Policy {
                name: name.clone(),
                maximize,
                overrides,
                buy,
            });
        }
        out
    }

    pub(super) fn metrics(&mut self) -> Vec<Metric> {
        let file = self.file;
        let mut out = Vec::new();
        for (name, metric) in &file.metrics {
            let at = format!("/metrics/{}", escape(name));
            self.identifier(name, &at);
            let code = self.expression(&metric.expr, &format!("{at}/expr"));
            out.extend(code.map(|code| Metric {
                name: name.clone(),
                aggregate: metric.agg,
                code,
            }));
        }
        out
    }

    pub(super) fn targets(&mut self) -> Vec<Target> {
        let file = self.file;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (i, target) in file.targets.iter().enumerate() {
            let at = format!("/targets/{i}");
            if !seen.insert(target.id.as_str()) {
                self.issue(format!("{at}/id"), format!("'{}' is used twice", target.id));
            }
            let [low, high] = target.range;
            match (low, high) {
                (None, None) => self.issue(format!("{at}/range"), "needs at least one limit"),
                (Some(l), Some(h)) if l > h => {
                    self.issue(
                        format!("{at}/range"),
                        format!("is reversed: {l} is above {h}"),
                    );
                }
                _ => {}
            }
            match self.measure(target) {
                Ok(measure) => out.push(Target {
                    id: target.id.clone(),
                    measure,
                    low,
                    high,
                }),
                Err((field, message)) => self.issue(format!("{at}{field}"), message),
            }
        }
        out
    }

    fn measure(&self, target: &TargetFile) -> Result<Measure, (&'static str, String)> {
        let metric = |field, name: &String| {
            let metrics = &self.file.metrics;
            metrics.get_index_of(name).ok_or_else(|| {
                let known = metrics.keys().map(String::as_str);
                (field, unknown("metric", name, known))
            })
        };
        let kinds = (
            &target.outcome,
            &target.metric,
            &target.stat,
            &target.item_impact,
        );
        match kinds {
            (Some(name), None, None, None) => self
                .outcomes
                .iter()
                .position(|o| o == name)
                .map(Measure::OutcomeShare)
                .ok_or_else(|| {
                    let known = self.outcomes.iter().map(String::as_str);
                    ("/outcome", unknown("outcome", name, known))
                }),
            (None, None, None, Some(name)) => metric("/item_impact", name).map(Measure::ItemImpact),
            (None, Some(name), Some(stat), None) => {
                let index = metric("/metric", name)?;
                let quantity = Quantity::parse(stat).ok_or_else(|| {
                    let message = format!("'{stat}' is not 'mean', a percentile such as 'p50', or a ratio such as 'p99/p50'");
                    ("/stat", message)
                })?;
                Ok(Measure::Metric(index, quantity))
            }
            _ => Err((
                "",
                "needs 'outcome', or 'metric' and 'stat', or 'item_impact'".into(),
            )),
        }
    }
}
