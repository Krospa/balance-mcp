//! Item worth, strategies, sensitivity and suggested fixes.

use balance_mcp_core::Verdict;
use eframe::egui::{self, ComboBox, Grid, RichText, Sense, Stroke, Ui, vec2};

use super::dots;
use super::numbers::readable;
use crate::app::{Action, App};
use crate::jobs::Task;
use crate::text::Text;
use crate::theme;

/// One row of a chart with bars to both sides of zero.
struct Bar {
    label: String,
    detail: String,
    value: f64,
    ci95: Option<[f64; 2]>,
    shown: String,
}

impl App {
    pub fn items(&mut self, ui: &mut Ui) {
        let text = self.text();
        let found_at = self.findings.items.as_ref().map(|f| f.revision);
        self.analysis_header(ui, text.items_hint, found_at, |app, ui| {
            let about = &app.document.about;
            let names: Vec<String> = about
                .outcomes
                .iter()
                .chain(&about.metrics)
                .cloned()
                .collect();
            ui.label(text.measured_on);
            choice(ui, "measure", &mut app.view.measure, &names, text.automatic);
            Task::Items {
                measure: app.view.measure.clone(),
            }
        });
        let Some(found) = &self.findings.items else {
            return;
        };
        let is_share = found.value.measure.starts_with("share of");
        let measure = found.value.measure.as_str();
        let outcome = measure
            .strip_prefix("share of '")
            .and_then(|m| m.strip_suffix('\''));
        let measure = match outcome {
            Some(outcome) => format!("{} {}", text.share_of, readable(outcome)),
            None => readable(measure),
        };
        ui.label(theme::hint(&measure));
        let bars = found.value.items.iter().map(|i| Bar {
            label: readable(&i.item),
            detail: format!("{} {}", text.taken, text.percentage(i.taken)),
            value: i.impact,
            ci95: Some(i.ci95),
            shown: signed(text, i.impact, is_share),
        });
        diverging(ui, &bars.collect::<Vec<_>>());
    }

    pub fn sensitivity(&mut self, ui: &mut Ui) {
        let text = self.text();
        let found_at = self.findings.sensitivity.as_ref().map(|f| f.revision);
        self.analysis_header(ui, text.sensitivity_hint, found_at, |app, ui| {
            let targets = &app.document.about.targets;
            let names: Vec<String> = targets.iter().map(|t| t.id.clone()).collect();
            ui.label(text.target);
            choice(
                ui,
                "target",
                &mut app.view.target,
                &names,
                text.first_missed,
            );
            Task::Sensitivity {
                target: app.view.target.clone(),
            }
        });
        let Some(found) = &self.findings.sensitivity else {
            return;
        };
        ui.label(RichText::new(readable(&found.value.target)).strong());
        let bars = found.value.influences.iter().filter_map(|i| {
            let [a, b] = i.tried;
            let change = i.change?;
            Some(Bar {
                label: self.path_name(&i.path),
                detail: format!("{} › {}", text.number(a), text.number(b)),
                value: change,
                ci95: i.ci95,
                shown: signed(text, change, false),
            })
        });
        diverging(ui, &bars.collect::<Vec<_>>());
        self.fixed_note(ui, &found.value.fixed_by_profile);
    }

    pub fn policies(&mut self, ui: &mut Ui) {
        let text = self.text();
        let found_at = self.findings.policies.as_ref().map(|f| f.revision);
        self.analysis_header(ui, text.policies_hint, found_at, |_, _| Task::Policies);
        let Some(found) = &self.findings.policies else {
            return;
        };
        let table = &found.value.policies;
        let shares = self.share_targets();
        // Narrower bars leave room for five kinds of players side by side.
        let column = (ui.available_width() - 200.0) / table.len().max(1) as f32;
        let bar = (column - 80.0).clamp(36.0, 120.0);
        egui::ScrollArea::horizontal().show(ui, |ui| {
            Grid::new("policies")
                .striped(true)
                .spacing(vec2(28.0, 8.0))
                .show(ui, |ui| {
                    ui.label("");
                    for name in table.keys() {
                        ui.label(RichText::new(readable(name)).strong());
                    }
                    ui.end_row();
                    let Some(first) = table.values().next() else {
                        return;
                    };
                    for id in first.targets.keys() {
                        ui.label(readable(id));
                        for result in table.values() {
                            let Some(result) = result.targets.get(id) else {
                                ui.label("");
                                continue;
                            };
                            let value = match result.value {
                                Some(v) if shares.contains(id) => text.percentage(v),
                                Some(v) => text.number(v),
                                None => "–".into(),
                            };
                            let word = theme::verdict_word(text, result.verdict);
                            let color = theme::verdict(result.verdict);
                            ui.label(RichText::new(format!("{value}  {word}")).color(color));
                        }
                        ui.end_row();
                    }
                    for outcome in first.outcomes.keys() {
                        ui.label(readable(outcome));
                        for result in table.values() {
                            let share = result.outcomes.get(outcome).copied().unwrap_or(0.0);
                            ui.horizontal(|ui| {
                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(bar, 12.0), Sense::hover());
                                let end = rect.left() + rect.width() * share as f32;
                                dots::bar(ui, rect, rect.left(), end, theme::BONE);
                                ui.label(text.percentage(share));
                            });
                        }
                        ui.end_row();
                    }
                    for metric in first.metrics.keys() {
                        ui.label(format!("{} ({})", readable(metric), text.average));
                        for result in table.values() {
                            let mean = result.metrics.get(metric).copied().unwrap_or(0.0);
                            ui.label(text.number(mean));
                        }
                        ui.end_row();
                    }
                    for upgrade in first.upgrades.keys() {
                        ui.label(format!("{} ({})", readable(upgrade), text.maxed_at));
                        for result in table.values() {
                            let Some(found) = result.upgrades.get(upgrade) else {
                                ui.label("");
                                continue;
                            };
                            ui.horizontal(|ui| {
                                ui.label(found.mean_time.map_or("–".into(), |t| text.number(t)));
                                if found.never_maxed > 0.0 {
                                    let never = text.percentage(found.never_maxed);
                                    ui.label(theme::hint(&format!("{never} {}", text.never)));
                                }
                            });
                        }
                        ui.end_row();
                    }
                    if table.values().any(|r| !r.overrides.is_empty()) {
                        ui.label(text.profile_params);
                        for result in table.values() {
                            ui.vertical(|ui| {
                                for (name, value) in &result.overrides {
                                    let own = format!("{} {}", readable(name), text.number(*value));
                                    ui.label(own);
                                }
                            });
                        }
                        ui.end_row();
                    }
                });
        });
        if table.values().any(|r| !r.upgrades.is_empty()) {
            ui.label(theme::hint(text.maxed_hint));
        }
    }

    /// Targets whose value is a share of runs.
    fn share_targets(&self) -> Vec<String> {
        let targets = self.document.about.targets.iter();
        targets
            .filter(|t| t.measure.starts_with("share of"))
            .map(|t| t.id.clone())
            .collect()
    }

    pub fn suggestions(&mut self, ui: &mut Ui) {
        let text = self.text();
        let found_at = self.findings.suggestions.as_ref().map(|f| f.revision);
        self.analysis_header(ui, text.suggest_hint, found_at, |_, _| Task::Suggest);
        let Some(found) = &self.findings.suggestions else {
            return;
        };
        let found = &found.value;
        if found.verdict == Some(Verdict::Pass) {
            ui.label(RichText::new(text.already_met).color(theme::PASS));
            return;
        }
        self.fixed_note(ui, &found.fixed_by_profile);
        let mut shown: Vec<_> = found.suggestions.iter().collect();
        if shown.is_empty() {
            let message = match &found.closest {
                Some(_) => text.no_fix,
                None => text.no_fix_at_all,
            };
            ui.label(message);
            shown.extend(&found.closest);
        }
        let shares = self.share_targets();
        let mut adopted = None;
        for suggestion in shown {
            let effect = &suggestion.effect;
            let frame = egui::Frame::new().fill(theme::PANEL).inner_margin(14);
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                for change in &effect.changes {
                    ui.horizontal(|ui| {
                        ui.label(self.path_name(&change.path));
                        let values = format!(
                            "{} › {}",
                            text.number(change.before),
                            text.number(change.after)
                        );
                        ui.label(RichText::new(values).size(17.0).color(theme::PORTAL));
                    });
                }
                for target in &effect.targets {
                    let is_share = shares.contains(&target.id);
                    let value = |v: Option<f64>| match v {
                        Some(v) if is_share => text.percentage(v),
                        Some(v) => text.number(v),
                        None => "–".into(),
                    };
                    ui.horizontal(|ui| {
                        ui.label(theme::hint(&readable(&target.id)));
                        ui.label(theme::hint(&format!("{} ›", value(target.before.value))));
                        let color = theme::verdict(target.after.verdict);
                        ui.label(RichText::new(value(target.after.value)).color(color));
                        ui.label(theme::hint(theme::verdict_word(text, target.after.verdict)));
                    });
                }
                if ui.button(text.try_it).clicked() {
                    // The search started from these changes, so they stay.
                    let mut all: Vec<(String, f64)> = self
                        .document
                        .changes()
                        .into_iter()
                        .map(|c| (c.path, c.value))
                        .collect();
                    all.extend(effect.changes.iter().map(|c| (c.path.clone(), c.after)));
                    adopted = Some(all);
                }
            });
            ui.add_space(4.0);
        }
        if !found.search_complete {
            ui.label(theme::hint(text.search_cut));
        }
        self.actions.extend(adopted.map(Action::Adopt));
    }
}

/// A list of names with an entry for "decide for me".
fn choice(ui: &mut Ui, id: &str, chosen: &mut Option<String>, names: &[String], automatic: &str) {
    let label = chosen.as_deref().map_or(automatic.to_string(), readable);
    ComboBox::from_id_salt(id)
        .selected_text(label)
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, None, automatic);
            for name in names {
                ui.selectable_value(chosen, Some(name.clone()), readable(name));
            }
        });
}

fn signed(text: &Text, value: f64, is_share: bool) -> String {
    let shown = if is_share {
        text.percentage(value.abs())
    } else {
        text.number(value.abs())
    };
    match value {
        v if v > 0.0 => format!("+{shown}"),
        v if v < 0.0 => format!("−{shown}"),
        _ => shown,
    }
}

fn diverging(ui: &mut Ui, bars: &[Bar]) {
    let ends = bars.iter().flat_map(|b| b.ci95.unwrap_or([b.value; 2]));
    let most = ends.fold(1e-12, |most: f64, v| most.max(v.abs()));
    let chart = (ui.available_width() - 420.0).max(120.0);
    Grid::new("bars")
        .num_columns(4)
        .striped(true)
        .spacing(vec2(14.0, 6.0))
        .show(ui, |ui| {
            for bar in bars {
                ui.label(&bar.label);
                ui.label(theme::hint(&bar.detail));
                let (rect, _) = ui.allocate_exact_size(vec2(chart, 12.0), Sense::hover());
                let x = |v: f64| rect.center().x + (v / most) as f32 * rect.width() * 0.5;
                // An effect that may well be zero is drawn faintly.
                let clear = bar.ci95.is_some_and(|[a, b]| a > 0.0 || b < 0.0);
                let color = if bar.value < 0.0 {
                    theme::CAPE
                } else {
                    theme::BONE
                };
                let color = if clear { color } else { theme::LOST };
                dots::bar(ui, rect, x(0.0), x(bar.value), color);
                if let Some([a, b]) = bar.ci95 {
                    let line = Stroke::new(2.0, theme::INK);
                    ui.painter().hline(x(a)..=x(b), rect.top() + 5.5, line);
                }
                ui.label(&bar.shown);
                ui.end_row();
            }
        });
}
