//! The fields of the form.

use eframe::egui::{self, CollapsingHeader, ComboBox, Grid, RichText, TextEdit, Ui};
use serde_json::{Map, Number, Value, json};

use super::Draft;
use crate::text::Text;
use crate::theme;
use crate::views::field;

const MODES: [&str; 3] = ["flat", "percent", "multiply"];
const STATS: [&str; 7] = ["mean", "p10", "p50", "p90", "p99", "p99/p50", "p90/p10"];

impl Draft {
    pub(super) fn form(&mut self, ui: &mut Ui, text: &'static Text) {
        section(ui, text.basics, true, |ui| self.basics(ui, text));
        section(ui, text.numbers, true, |ui| self.params(ui, text));
        if self.json["tables"].is_object() {
            section(ui, text.waves, true, |ui| self.tables(ui, text));
        }
        section(ui, text.items, true, |ui| self.items(ui, text));
        section(ui, text.targets, true, |ui| self.targets(ui, text));
    }

    fn basics(&mut self, ui: &mut Ui, text: &'static Text) {
        Grid::new("basics")
            .num_columns(2)
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                for (key, label) in [("name", text.name), ("description", text.description)] {
                    let mut value = self.string(key);
                    let label = ui.label(label);
                    let edit = TextEdit::singleline(&mut value).desired_width(420.0);
                    if ui.add(edit).labelled_by(label.id).changed() {
                        self.json[key] = value.into();
                    }
                    ui.end_row();
                }
                let clock = &mut self.json["clock"];
                ui.label(text.longest);
                whole(ui, &mut clock["max_steps"], 1);
                ui.end_row();
                ui.label(text.unit);
                let mut unit = clock["unit"].as_str().unwrap_or_default().to_string();
                if ui
                    .add(TextEdit::singleline(&mut unit).desired_width(80.0))
                    .changed()
                {
                    clock["unit"] = unit.into();
                }
                ui.end_row();
            });
    }

    fn params(&mut self, ui: &mut Ui, text: &'static Text) {
        ui.label(theme::hint(text.params_hint));
        let Some(params) = self.section("params") else {
            return;
        };
        for (name, value) in params {
            ui.horizontal(|ui| {
                theme::column_label(ui, 150.0, spaced(name));
                number(ui, text, value);
            });
        }
    }

    fn tables(&mut self, ui: &mut Ui, text: &'static Text) {
        let Some(tables) = self.section("tables") else {
            return;
        };
        for (name, rows) in tables {
            let Some(rows) = rows.as_array_mut() else {
                continue;
            };
            ui.label(RichText::new(spaced(name)).strong());
            let mut removed = None;
            for (i, row) in rows.iter_mut().enumerate() {
                let Some(row) = row.as_object_mut() else {
                    continue;
                };
                ui.push_id((name, i), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("{} {}", text.stage, i + 1));
                        ui.label(theme::hint(text.from));
                        // Every table has to start at 0.
                        ui.add_enabled_ui(i > 0, |ui| {
                            plain(ui, text, row.entry("from").or_insert(json!(0)));
                        });
                        if i > 0 && ui.small_button(text.remove).clicked() {
                            removed = Some(i);
                        }
                    });
                    for (column, value) in row.iter_mut().filter(|(key, _)| *key != "from") {
                        ui.horizontal(|ui| {
                            ui.add_space(20.0);
                            theme::column_label(ui, 122.0, spaced(column));
                            number(ui, text, value);
                        });
                    }
                });
            }
            if let Some(i) = removed {
                rows.remove(i);
            }
            if ui.button(text.add_stage).clicked() {
                add_stage(rows);
            }
        }
    }

    fn items(&mut self, ui: &mut Ui, text: &'static Text) {
        let stats: Vec<String> = match self.json["stats"].as_object() {
            Some(stats) => stats.keys().cloned().collect(),
            None => Vec::new(),
        };
        if stats.is_empty() {
            ui.label(theme::hint(text.no_items));
            return;
        }
        let Some(items) = self.section("items") else {
            return;
        };
        let mut change = None;
        for (index, (name, item)) in items.iter_mut().enumerate() {
            ui.push_id(index, |ui| {
                CollapsingHeader::new(spaced(name))
                    .id_salt("item")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if let Some(new) = rename(ui, text, name) {
                                change = Some(ItemChange::Rename(index, new));
                            }
                            if ui.button(text.duplicate).clicked() {
                                change = Some(ItemChange::Duplicate(index));
                            }
                            if ui.button(text.remove).clicked() {
                                change = Some(ItemChange::Remove(index));
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(text.max_stacks);
                            whole(ui, &mut item["max_stacks"], 1);
                        });
                        ui.horizontal(|ui| {
                            ui.label(text.weight);
                            number(ui, text, &mut item["weight"]);
                        });
                        effects(ui, text, &mut item["effects"], &stats);
                    });
            });
        }
        if ui.button(text.add_item).clicked() {
            change = Some(ItemChange::Add);
        }
        if let Some(change) = change {
            change.apply(items, &stats[0]);
        }
    }

    fn targets(&mut self, ui: &mut Ui, text: &'static Text) {
        let about = self.about.as_ref();
        let outcomes = about.map(|a| a.outcomes.clone()).unwrap_or_default();
        let metrics = about.map(|a| a.metrics.clone()).unwrap_or_default();
        let Some(root) = self.json.as_object_mut() else {
            return;
        };
        let targets = root.entry("targets").or_insert(json!([]));
        let Some(targets) = targets.as_array_mut() else {
            return;
        };
        let mut removed = None;
        for (i, target) in targets.iter_mut().enumerate() {
            let Some(target) = target.as_object_mut() else {
                continue;
            };
            ui.push_id(("target", i), |ui| {
                ui.horizontal(|ui| {
                    let mut id = target["id"].as_str().unwrap_or_default().to_string();
                    if ui
                        .add(TextEdit::singleline(&mut id).desired_width(130.0))
                        .changed()
                    {
                        target["id"] = identifier(&id).into();
                    }
                    measure(ui, text, target, &outcomes, &metrics);
                    if ui.small_button(text.remove).clicked() {
                        removed = Some(i);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    let is_share = target.contains_key("outcome");
                    if let Some(range) = target.get_mut("range") {
                        limit(ui, text, &mut range[0], text.at_least, is_share);
                        limit(ui, text, &mut range[1], text.at_most, is_share);
                    }
                });
            });
        }
        if let Some(i) = removed {
            targets.remove(i);
        }
        if ui.button(text.add_target).clicked()
            && let Some(outcome) = outcomes.first()
        {
            let taken: Vec<&str> = targets.iter().filter_map(|t| t["id"].as_str()).collect();
            let id = free_name("target", |name| taken.contains(&name));
            targets.push(json!({ "id": id, "outcome": outcome, "range": [0.4, 0.6] }));
        }
    }
}

enum ItemChange {
    Add,
    Rename(usize, String),
    Duplicate(usize),
    Remove(usize),
}

impl ItemChange {
    fn apply(self, items: &mut Map<String, Value>, stat: &str) {
        match self {
            Self::Add => {
                let effect = json!({
                    "stat": stat, "mode": "percent", "value": { "value": 0.1, "bounds": [0.02, 0.5] }
                });
                let name = free_name("item", |n| items.contains_key(n));
                items.insert(
                    name,
                    json!({ "weight": 5, "max_stacks": 3, "effects": [effect] }),
                );
            }
            // The order in the file is the order on screen, so it has to stay.
            Self::Rename(index, new) => {
                if !items.contains_key(&new) {
                    let old = std::mem::take(items);
                    for (i, (name, item)) in old.into_iter().enumerate() {
                        items.insert(if i == index { new.clone() } else { name }, item);
                    }
                }
            }
            Self::Duplicate(index) => {
                if let Some((name, item)) = items.iter().nth(index) {
                    let copy = item.clone();
                    let name = free_name(name, |n| items.contains_key(n));
                    items.insert(name, copy);
                }
            }
            Self::Remove(index) => {
                if let Some(name) = items.keys().nth(index).cloned() {
                    items.shift_remove(&name);
                }
            }
        }
    }
}

fn section(ui: &mut Ui, title: &str, open: bool, body: impl FnOnce(&mut Ui)) {
    let title = RichText::new(title).size(16.0);
    CollapsingHeader::new(title)
        .default_open(open)
        .show(ui, body);
}

fn effects(ui: &mut Ui, text: &'static Text, effects: &mut Value, stats: &[String]) {
    let Some(effects) = effects.as_array_mut() else {
        return;
    };
    let mut removed = None;
    for (i, effect) in effects.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                ui.label(text.changes_stat);
                let names: Vec<(&str, String)> =
                    stats.iter().map(|s| (s.as_str(), spaced(s))).collect();
                pick(ui, "stat", &mut effect["stat"], &names);
                let modes = [text.flat, text.percent, text.multiply];
                let modes: Vec<(&str, String)> =
                    MODES.into_iter().zip(modes.map(String::from)).collect();
                pick(ui, "mode", &mut effect["mode"], &modes);
                if ui.small_button("×").on_hover_text(text.remove).clicked() {
                    removed = Some(i);
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                number(ui, text, &mut effect["value"]);
            });
        });
    }
    if let Some(i) = removed {
        effects.remove(i);
    }
    if ui.small_button(text.add_effect).clicked()
        && let Some(stat) = stats.first()
    {
        effects.push(json!({ "stat": stat, "mode": "flat", "value": 1 }));
    }
}

/// Name field that takes effect when it is left, not at every letter.
fn rename(ui: &mut Ui, text: &Text, name: &str) -> Option<String> {
    let id = ui.scope_id().with("name");
    let stored: Option<String> = ui.data(|d| d.get_temp(id));
    let mut value = stored.unwrap_or_else(|| name.to_string());
    ui.label(text.name);
    let response = ui.add(TextEdit::singleline(&mut value).desired_width(160.0));
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, value));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(id));
    let new = identifier(&value);
    (response.lost_focus() && !new.is_empty() && new != name).then_some(new)
}

/// What a target measures.
fn measure(
    ui: &mut Ui,
    text: &Text,
    target: &mut Map<String, Value>,
    outcomes: &[String],
    metrics: &[String],
) {
    const KINDS: [&str; 3] = ["outcome", "metric", "item_impact"];
    let current = KINDS
        .into_iter()
        .find(|k| target.contains_key(*k))
        .unwrap_or(KINDS[0]);
    let mut kind = current;
    let label = |kind: &str| match kind {
        "outcome" => text.share_of,
        "metric" => text.metric_stat,
        _ => text.impact_on,
    };
    ComboBox::from_id_salt("kind")
        .selected_text(label(kind))
        .width(200.0)
        .show_ui(ui, |ui| {
            for option in KINDS {
                // Without metrics or outcomes there would be nothing to choose.
                let names = if option == "outcome" {
                    outcomes
                } else {
                    metrics
                };
                if !names.is_empty() {
                    ui.selectable_value(&mut kind, option, label(option));
                }
            }
        });
    let names = if kind == "outcome" { outcomes } else { metrics };
    if kind != current
        && let Some(first) = names.first()
    {
        for key in KINDS.into_iter().chain(["stat"]) {
            target.shift_remove(key);
        }
        target.insert(kind.into(), first.clone().into());
        if kind == "metric" {
            target.insert("stat".into(), "mean".into());
        }
    }
    let names: Vec<(&str, String)> = names.iter().map(|n| (n.as_str(), spaced(n))).collect();
    if let Some(name) = target.get_mut(kind) {
        pick(ui, "of", name, &names);
    }
    if let Some(stat) = target.get_mut("stat") {
        let stats = STATS.map(|s| {
            (
                s,
                if s == "mean" {
                    text.mean.into()
                } else {
                    s.to_string()
                },
            )
        });
        pick(ui, "statistic", stat, &stats);
    }
}

/// One end of a target's range, which may be open. Shares are shown in percent.
fn limit(ui: &mut Ui, text: &'static Text, value: &mut Value, label: &str, is_share: bool) {
    let scale = if is_share { 100.0 } else { 1.0 };
    let mut on = !value.is_null();
    if ui.checkbox(&mut on, label).changed() {
        *value = if on { json!(0) } else { Value::Null };
    }
    if let Some(number) = value.as_f64() {
        let mut shown = number * scale;
        let mut input = field(text, &mut shown);
        if is_share {
            input = input.range(0.0..=100.0).speed(0.2).suffix(" %");
        }
        if ui.add(input).changed() {
            *value = to_json(tidy(shown / scale));
        }
    }
}

/// A number that may be adjustable within limits.
fn number(ui: &mut Ui, text: &'static Text, json: &mut Value) {
    let mut adjustable = json.is_object();
    if adjustable {
        plain(ui, text, &mut json["value"]);
    } else {
        plain(ui, text, json);
    }
    let toggle = ui.checkbox(&mut adjustable, text.adjustable);
    if toggle.on_hover_text(text.adjustable_hint).changed() {
        *json = if adjustable {
            let value = json.as_f64().unwrap_or(0.0);
            let limits = if value == 0.0 {
                [0.0, 1.0]
            } else {
                [value * 0.5, value * 2.0]
            };
            let [low, high] = limits.map(tidy).map(to_json);
            let (low, high) = if value < 0.0 {
                (high, low)
            } else {
                (low, high)
            };
            json!({ "value": json.clone(), "bounds": [low, high] })
        } else {
            json["value"].clone()
        };
    }
    if let Some(bounds) = json.get_mut("bounds").filter(|b| b.is_array()) {
        ui.label(theme::hint(text.lowest_allowed));
        plain(ui, text, &mut bounds[0]);
        ui.label(theme::hint(text.highest_allowed));
        plain(ui, text, &mut bounds[1]);
    }
}

fn plain(ui: &mut Ui, text: &'static Text, json: &mut Value) {
    let mut value = json.as_f64().unwrap_or(0.0);
    if ui.add(field(text, &mut value)).changed() {
        *json = to_json(tidy(value));
    }
}

fn whole(ui: &mut Ui, json: &mut Value, least: u64) {
    let mut value = json.as_u64().unwrap_or(least);
    if ui
        .add(egui::DragValue::new(&mut value).range(least..=1_000_000))
        .changed()
    {
        *json = value.into();
    }
}

fn pick(ui: &mut Ui, id: &str, json: &mut Value, options: &[(&str, String)]) {
    let current = json.as_str().unwrap_or_default().to_string();
    let label = options
        .iter()
        .find(|o| o.0 == current)
        .map_or(current.as_str(), |o| &o.1);
    let mut chosen = current.as_str();
    ComboBox::from_id_salt(id)
        .selected_text(label)
        .show_ui(ui, |ui| {
            for (option, label) in options {
                ui.selectable_value(&mut chosen, option, label);
            }
        });
    if chosen != current {
        *json = chosen.into();
    }
}

/// Copies the last stage and starts it later.
pub(super) fn add_stage(rows: &mut Vec<Value>) {
    let start = |row: Option<&Value>| row.and_then(|r| r["from"].as_f64()).unwrap_or(0.0);
    let last = start(rows.last());
    let before = start(rows.len().checked_sub(2).and_then(|i| rows.get(i)));
    let gap = if last > before { last - before } else { 60.0 };
    if let Some(mut row) = rows.last().cloned() {
        row["from"] = to_json(tidy(last + gap));
        rows.push(row);
    }
}

/// Whole numbers are written without a decimal point, as people do.
pub(super) fn to_json(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        return json!(value as i64);
    }
    Number::from_f64(value).map_or(json!(0), Value::Number)
}

/// Removes noise such as 0.30000000000000004.
fn tidy(value: f64) -> f64 {
    format!("{value:.6e}").parse().unwrap_or(value)
}

/// Turns what was typed into a name that the format allows.
pub(super) fn identifier(typed: &str) -> String {
    let mut out = String::new();
    for c in typed.trim().chars() {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' => out.push(c),
            'ç' => out.push('c'),
            'Ç' => out.push('C'),
            'ğ' => out.push('g'),
            'Ğ' => out.push('G'),
            'ı' => out.push('i'),
            'İ' => out.push('I'),
            'ö' => out.push('o'),
            'Ö' => out.push('O'),
            'ş' => out.push('s'),
            'Ş' => out.push('S'),
            'ü' => out.push('u'),
            'Ü' => out.push('U'),
            _ => out.push('_'),
        }
    }
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        out.insert(0, '_');
    }
    out
}

fn free_name(base: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let stem = base
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end_matches('_');
    (2..)
        .map(|n| format!("{stem}_{n}"))
        .find(|name| !is_taken(name))
        .unwrap_or_else(|| stem.into())
}

fn spaced(id: &str) -> String {
    id.replace('_', " ")
}
