//! Checks a parsed model file and turns it into a [`Program`].

mod goals;
mod rules;
mod shop;
mod world;

use std::collections::{HashMap, HashSet};

use super::program::{DerivedRule, Program};
use super::shop::Policy;
use super::{Issue, ModelFile, Number, Source, escape};
use crate::expr::{self, Code, Resolved};

const MAX_STEPS: u32 = 1_000_000;

/// Compiles a model, with the params of a policy in place if one is given.
pub(super) fn compile(file: &ModelFile, policy: Option<&Policy>) -> Result<Program, Vec<Issue>> {
    let mut c = Compiler::new(file);
    let program = c.run(policy.map_or(&[], |p| &p.overrides));
    if c.issues.is_empty() {
        Ok(program)
    } else {
        Err(c.issues)
    }
}

struct Compiler<'a> {
    file: &'a ModelFile,
    issues: Vec<Issue>,
    /// Names usable at this point. Grows as sections are compiled, so an
    /// expression can only see what has already been computed.
    names: HashMap<String, Resolved>,
    /// Every name in the file, to tell "not yet available" from "unknown".
    declared: HashSet<String>,
    slot_names: Vec<String>,
    outcomes: Vec<String>,
}

impl<'a> Compiler<'a> {
    fn new(file: &'a ModelFile) -> Self {
        let columns = file.tables.iter().flat_map(|(table, rows)| {
            let first = rows.first().into_iter().flat_map(|row| row.keys());
            first.map(move |column| format!("{table}.{column}"))
        });
        let mut declared: HashSet<String> = columns.collect();
        declared.extend(file.shop.keys().map(|name| format!("shop.{name}")));
        declared.insert("t".into());
        declared.extend(file.params.keys().cloned());
        declared.extend(file.stats.keys().cloned());
        declared.extend(file.state.keys().cloned());
        declared.extend(file.derived.keys().cloned());
        Self {
            file,
            issues: Vec::new(),
            names: HashMap::new(),
            declared,
            slot_names: vec!["t".into()],
            outcomes: Vec::new(),
        }
    }

    fn run(&mut self, overrides: &[(String, f64)]) -> Program {
        let file = self.file;
        self.clock();
        for (name, number) in &file.params {
            let at = format!("/params/{}", escape(name));
            let replaced = overrides.iter().find(|(n, _)| n == name);
            let value = replaced.map_or(number.value, |(_, value)| *value);
            self.define(name, Resolved::Constant(value), &at);
            self.number(number, &at);
        }
        let stats = self.section("stats", &file.stats);
        let state = self.section("state", &file.state);
        self.names.insert("t".into(), Resolved::Slot(0));
        let tables = self.tables();
        let mut shop = self.shop();
        let derived: Vec<DerivedRule> = self
            .section("derived", &file.derived)
            .into_iter()
            .map(|(slot, code)| DerivedRule { slot, code })
            .collect();
        let timeout_outcome = self.outcome(&file.clock.timeout_outcome);
        let (items, modifiers) = self.items();
        let stat_slots: Vec<usize> = stats.iter().map(|(slot, _)| *slot).collect();
        // What a purchase changes: stats, levels and money.
        let traded = shop.upgrades.iter().flat_map(|u| [u.level, u.currency]);
        let purchase: Vec<usize> = stat_slots.iter().copied().chain(traded).collect();
        shop.after_purchase = affected(&derived, purchase.iter().copied());
        let rules = self.rules(&derived, &stat_slots, &purchase);
        let policies = self.policies();
        let metrics = self.metrics();
        let targets = self.targets();
        let table_slots = tables
            .iter()
            .flat_map(|t| t.first_slot..t.first_slot + t.columns);
        Program {
            step: file.clock.step,
            unit: file.clock.unit.clone(),
            max_steps: file.clock.max_steps,
            timeout_outcome,
            slot_count: self.slot_names.len(),
            after_time: affected(&derived, [0]),
            after_tables: affected(&derived, table_slots.chain([0])),
            after_stats: affected(&derived, stat_slots),
            slot_names: std::mem::take(&mut self.slot_names),
            stats,
            state,
            derived,
            tables,
            items,
            modifiers,
            shop,
            rules,
            policies,
            metrics,
            outcomes: std::mem::take(&mut self.outcomes),
            targets,
        }
    }

    fn issue(&mut self, pointer: impl Into<String>, message: impl Into<String>) {
        self.issues.push(Issue::new(pointer, message));
    }

    fn clock(&mut self) {
        let clock = &self.file.clock;
        if !(clock.step.is_finite() && clock.step > 0.0) {
            self.issue("/clock/step", "must be above 0");
        }
        if !(1..=MAX_STEPS).contains(&clock.max_steps) {
            self.issue("/clock/max_steps", format!("must be from 1 to {MAX_STEPS}"));
        }
        if clock.timeout_outcome.is_empty() {
            self.issue("/clock/timeout_outcome", "must not be empty");
        }
    }

    fn number(&mut self, number: &Number, at: &str) {
        if let Some(problem) = number.problem() {
            self.issue(at, problem);
        }
    }

    fn identifier(&mut self, name: &str, at: &str) {
        let mut chars = name.chars();
        let valid = chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            self.issue(
                at,
                format!("'{name}' is not a valid ID; use letters, digits and '_', not starting with a digit"),
            );
        }
    }

    fn define(&mut self, name: &str, value: Resolved, at: &str) {
        self.identifier(name, at);
        if expr::is_reserved(name) {
            self.issue(
                at,
                format!("'{name}' is reserved by the expression language"),
            );
        }
        if self.names.insert(name.into(), value).is_some() {
            self.issue(
                at,
                format!("'{name}' is already defined in another section"),
            );
        }
    }

    fn slot(&mut self, name: String) -> usize {
        self.slot_names.push(name);
        self.slot_names.len() - 1
    }

    /// Compiles a section whose entries may use the entries above them.
    fn section(
        &mut self,
        section: &str,
        entries: &indexmap::IndexMap<String, Source>,
    ) -> Vec<(usize, Code)> {
        let mut out = Vec::new();
        for (name, source) in entries {
            let at = format!("/{section}/{}", escape(name));
            let code = self.expression(source, &at);
            let slot = self.slot(name.clone());
            self.define(name, Resolved::Slot(slot), &at);
            out.extend(code.map(|code| (slot, code)));
        }
        out
    }

    fn expression(&mut self, source: &Source, at: &str) -> Option<Code> {
        let result =
            expr::parse(&source.0).and_then(|ast| expr::compile(&ast, &|name| self.resolve(name)));
        match result {
            Ok(code) => Some(code),
            Err(error) => {
                self.issue(at, error.to_string());
                None
            }
        }
    }

    fn resolve(&self, name: &str) -> Result<Resolved, String> {
        if let Some(resolved) = self.names.get(name) {
            return Ok(*resolved);
        }
        if self.declared.contains(name) {
            return Err(format!(
                "'{name}' is not available here; the order is params, stats, state, then t, tables and shop levels, then derived, \
                 and each entry sees only the ones above it"
            ));
        }
        Err(unknown("name", name, self.names.keys().map(String::as_str)))
    }

    fn outcome(&mut self, name: &str) -> usize {
        if let Some(i) = self.outcomes.iter().position(|o| o == name) {
            return i;
        }
        self.outcomes.push(name.into());
        self.outcomes.len() - 1
    }
}

/// Derived values that depend, directly or not, on the changed slots.
fn affected(derived: &[DerivedRule], changed: impl IntoIterator<Item = usize>) -> Vec<usize> {
    let mut changed: HashSet<usize> = changed.into_iter().collect();
    let mut out = Vec::new();
    for (i, rule) in derived.iter().enumerate() {
        if rule.code.slots().iter().any(|s| changed.contains(s)) {
            changed.insert(rule.slot);
            out.push(i);
        }
    }
    out
}

fn unknown<'n>(kind: &str, name: &str, known: impl Iterator<Item = &'n str>) -> String {
    let mut known: Vec<&str> = known.collect();
    known.sort_unstable();
    let close = known
        .iter()
        .map(|k| (strsim::damerau_levenshtein(name, k), *k))
        .min()
        .filter(|(distance, k)| *distance <= 1 + k.len() / 4);
    match close {
        Some((_, k)) => format!("unknown {kind} '{name}'; did you mean '{k}'?"),
        None if known.is_empty() => format!("unknown {kind} '{name}'; none are defined"),
        None if known.len() <= 12 => {
            format!("unknown {kind} '{name}'; available: {}", known.join(", "))
        }
        None => format!("unknown {kind} '{name}'"),
    }
}
