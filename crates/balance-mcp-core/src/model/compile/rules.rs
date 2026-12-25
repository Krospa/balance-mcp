//! Rules and their actions.

use std::collections::HashSet;

use super::super::program::{Action, Choice, DerivedRule, Offer, Rule};
use super::{Compiler, affected, unknown};
use crate::expr::Resolved;
use crate::model::ActionFile;

const MAX_OFFER: u32 = 100;

impl Compiler<'_> {
    pub(super) fn rules(
        &mut self,
        derived: &[DerivedRule],
        stats: &[usize],
        purchase: &[usize],
    ) -> Vec<Rule> {
        let file = self.file;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (stream, rule) in file.rules.iter().enumerate() {
            let at = format!("/rules/{stream}");
            self.identifier(&rule.id, &format!("{at}/id"));
            if !seen.insert(rule.id.as_str()) {
                self.issue(format!("{at}/id"), format!("'{}' is used twice", rule.id));
            }
            if rule.every == Some(0) {
                self.issue(format!("{at}/every"), "must be 1 or more steps");
            }
            let when = rule
                .when
                .as_ref()
                .and_then(|s| self.expression(s, &format!("{at}/when")));
            let chance = rule
                .chance
                .as_ref()
                .and_then(|s| self.expression(s, &format!("{at}/chance")))
                .map(|probability| Choice {
                    probability,
                    stream,
                });
            let mut changed = Vec::new();
            let mut actions = Vec::new();
            for (i, action) in rule.actions.iter().enumerate() {
                let at = format!("{at}/do/{i}");
                let action = self.action(action, stream, &at);
                match &action {
                    Some(Action::Set(slot, _) | Action::Add(slot, _)) => changed.push(*slot),
                    Some(Action::Offer(_)) => changed.extend(stats),
                    Some(Action::Shop) => changed.extend(purchase),
                    _ => {}
                }
                actions.extend(action);
            }
            out.push(Rule {
                id: rule.id.clone(),
                every: rule.every.unwrap_or(1),
                when,
                chance,
                actions,
                refresh: affected(derived, changed),
            });
        }
        out
    }

    fn action(&mut self, action: &ActionFile, stream: usize, at: &str) -> Option<Action> {
        match action {
            ActionFile::Set { target, value } | ActionFile::Add { target, value } => {
                let code = self.expression(value, &format!("{at}/value"));
                let slot = self.state_slot(target, &format!("{at}/target"));
                let (code, slot) = (code?, slot?);
                Some(match action {
                    ActionFile::Set { .. } => Action::Set(slot, code),
                    _ => Action::Add(slot, code),
                })
            }
            ActionFile::Offer { count } => {
                if !(1..=MAX_OFFER).contains(count) {
                    self.issue(
                        format!("{at}/count"),
                        format!("must be from 1 to {MAX_OFFER}"),
                    );
                }
                if self.file.items.is_empty() {
                    self.issue(at, "an offer needs at least one entry in 'items'");
                }
                Some(Action::Offer(Offer {
                    count: *count as usize,
                    stream,
                }))
            }
            ActionFile::Shop {} => {
                if self.file.shop.is_empty() {
                    self.issue(at, "opening the shop needs at least one entry in 'shop'");
                }
                Some(Action::Shop)
            }
            ActionFile::End { outcome } => {
                if outcome.is_empty() {
                    self.issue(format!("{at}/outcome"), "must not be empty");
                }
                Some(Action::End(self.outcome(outcome)))
            }
        }
    }

    pub(super) fn state_slot(&mut self, target: &str, at: &str) -> Option<usize> {
        if self.file.state.contains_key(target)
            && let Some(Resolved::Slot(slot)) = self.names.get(target)
        {
            return Some(*slot);
        }
        let message = if self.declared.contains(target) {
            format!("'{target}' cannot be changed by a rule; only 'state' values can")
        } else {
            unknown(
                "state value",
                target,
                self.file.state.keys().map(String::as_str),
            )
        };
        self.issue(at, message);
        None
    }
}
