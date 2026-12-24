//! Tables and items.

use super::super::program::{Item, Modifier, Table};
use super::{Compiler, unknown};
use crate::expr::Resolved;
use crate::model::escape;

const MAX_STACKS: u32 = 10_000;

impl Compiler<'_> {
    pub(super) fn tables(&mut self) -> Vec<Table> {
        let file = self.file;
        let mut out = Vec::new();
        for (name, rows) in &file.tables {
            let at = format!("/tables/{}", escape(name));
            self.identifier(name, &at);
            let Some(first) = rows.first() else {
                self.issue(at, "needs at least one row");
                continue;
            };
            let columns: Vec<&String> = first.keys().filter(|k| *k != "from").collect();
            let first_slot = self.slot_names.len();
            for column in &columns {
                self.identifier(column, &format!("{at}/0/{}", escape(column)));
                let full = format!("{name}.{column}");
                let slot = self.slot(full.clone());
                self.names.insert(full, Resolved::Slot(slot));
            }
            let mut table = Table {
                name: name.clone(),
                first_slot,
                columns: columns.len(),
                starts: Vec::new(),
                cells: Vec::new(),
            };
            let mut previous = None;
            for (i, row) in rows.iter().enumerate() {
                let at = format!("{at}/{i}");
                for (column, number) in row {
                    self.number(number, &format!("{at}/{}", escape(column)));
                }
                if row.len() != first.len() || !row.keys().all(|k| first.contains_key(k)) {
                    self.issue(&at, "must have the same columns as the first row");
                }
                table
                    .cells
                    .extend(columns.iter().map(|c| row.get(*c).map_or(0.0, |n| n.value)));
                let Some(from) = row.get("from") else {
                    self.issue(&at, "needs a 'from' time");
                    continue;
                };
                if from.tuning.is_some() {
                    self.issue(format!("{at}/from"), "must be a plain number");
                }
                match previous {
                    None if from.value != 0.0 => {
                        self.issue(format!("{at}/from"), "the first row must start at 0");
                    }
                    Some(p) if from.value <= p => {
                        self.issue(format!("{at}/from"), "must be later than the row above");
                    }
                    _ => {}
                }
                previous = Some(from.value);
                table.starts.push(first_step(
                    from.value,
                    file.clock.step,
                    file.clock.max_steps,
                ));
            }
            out.push(table);
        }
        out
    }

    pub(super) fn items(&mut self) -> (Vec<Item>, Vec<Modifier>) {
        let file = self.file;
        let mut items = Vec::new();
        let mut modifiers = Vec::new();
        for (index, (name, item)) in file.items.iter().enumerate() {
            let at = format!("/items/{}", escape(name));
            self.identifier(name, &at);
            self.number(&item.weight, &format!("{at}/weight"));
            if item.weight.value < 0.0 {
                self.issue(format!("{at}/weight"), "must not be negative");
            }
            if !(1..=MAX_STACKS).contains(&item.max_stacks) {
                self.issue(
                    format!("{at}/max_stacks"),
                    format!("must be from 1 to {MAX_STACKS}"),
                );
            }
            for (i, effect) in item.effects.iter().enumerate() {
                let at = format!("{at}/effects/{i}");
                self.number(&effect.value, &format!("{at}/value"));
                let Some(stat) = file.stats.get_index_of(&effect.stat) else {
                    let message =
                        unknown("stat", &effect.stat, file.stats.keys().map(String::as_str));
                    self.issue(format!("{at}/stat"), message);
                    continue;
                };
                modifiers.push(Modifier {
                    stat,
                    item: index,
                    mode: effect.mode,
                    value: effect.value.value,
                });
            }
            items.push(Item {
                name: name.clone(),
                weight: item.weight.value,
                max_stacks: item.max_stacks,
            });
        }
        modifiers.sort_by_key(|m| m.stat);
        (items, modifiers)
    }
}

/// The 1-based step at whose start `from` has been reached.
fn first_step(from: f64, step: f64, max_steps: u32) -> u32 {
    let usable = step.is_finite() && step > 0.0 && from.is_finite();
    let mut i = if usable && from > 0.0 {
        (from / step).ceil().min(f64::from(max_steps)) as u32
    } else {
        0
    };
    // Division can round either way; settle it with the exact comparison.
    while i > 0 && f64::from(i - 1) * step >= from {
        i -= 1;
    }
    while usable && i <= max_steps && f64::from(i) * step < from {
        i += 1;
    }
    i + 1
}
