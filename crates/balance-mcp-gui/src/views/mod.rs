//! What the window shows.

mod analysis;
mod dots;
mod numbers;
mod results;
mod run;

use std::collections::BTreeSet;

use eframe::egui::{self, Color32, RichText, Ui};

use crate::app::{Action, App, Notice, Tab};
use crate::jobs::Task;
use crate::soft;
use crate::text::Text;
use crate::theme;

pub use numbers::{field, readable};

/// Choices that only matter to the views.
#[derive(Debug, Default)]
pub struct ViewState {
    /// Metric in the charts.
    metric: usize,
    spread: Option<results::Spread>,
    /// What item impact is measured on.
    measure: Option<String>,
    /// Target of the sensitivity analysis.
    target: Option<String>,
    run: u64,
    /// Lines hidden in the chart of one run.
    hidden: BTreeSet<String>,
}

impl ViewState {
    pub fn forget_charts(&mut self) {
        self.spread = None;
    }
}

/// Name of a sample or template.
pub fn sample_name(text: &Text, sample: &str) -> &'static str {
    match sample {
        "survivor" => text.survivor,
        "gacha" => text.gacha,
        "duel" => text.duel,
        "roguelite" => text.roguelite,
        _ => text.idle,
    }
}

impl App {
    /// The button that starts a test, followed by how to test.
    pub fn test_controls(&mut self, ui: &mut Ui) {
        let text = self.text();
        let before = (self.prefs.runs, self.seed, self.policy.clone());
        let run = ui.add(theme::band_button(text.run));
        if run.on_hover_text("F5").clicked() {
            self.actions.push(Action::Run);
        }
        ui.add_space(12.0);
        let label = ui.label(text.runs);
        let list = egui::ComboBox::from_id_salt("runs")
            .selected_text(text.number(self.prefs.runs as f64))
            .show_ui(ui, |ui| {
                for runs in [1_000, 5_000, 20_000, 50_000, 200_000] {
                    let label = text.number(runs as f64);
                    ui.selectable_value(&mut self.prefs.runs, runs, label);
                }
            });
        list.response.labelled_by(label.id);
        if self.document.about.policies.len() > 1 {
            let label = ui.label(text.bot);
            let policies = &self.document.about.policies;
            let mut chosen = self.policy.clone().unwrap_or_else(|| policies[0].clone());
            egui::ComboBox::from_id_salt("policy")
                .selected_text(numbers::readable(&chosen))
                .show_ui(ui, |ui| {
                    for policy in policies {
                        let label = numbers::readable(policy);
                        ui.selectable_value(&mut chosen, policy.clone(), label);
                    }
                })
                .response
                .labelled_by(label.id)
                .on_hover_text(text.bot_hint);
            let default = chosen == policies[0];
            self.policy = (!default).then_some(chosen);
        }
        let label = ui.label(text.seed);
        ui.add(egui::DragValue::new(&mut self.seed).speed(0.1))
            .labelled_by(label.id)
            .on_hover_text(text.seed_hint);
        if before != (self.prefs.runs, self.seed, self.policy.clone()) {
            self.actions.push(Action::Refresh);
        }
    }

    pub fn notice_bar(&mut self, ui: &mut Ui) {
        let warning = (self.document.shop_is_closed && !self.warning_is_read)
            .then(|| (self.text().shop_is_closed.to_owned(), theme::UNCLEAR));
        let notice = self.notice.as_ref().map(|notice| match notice {
            Notice::Good(message) => (message.clone(), theme::PASS),
            Notice::Bad(message) => (message.clone(), theme::CAPE),
        });
        if notice.is_none() && warning.is_none() {
            return;
        }
        let line = |ui: &mut Ui, (message, color): (String, Color32)| {
            ui.horizontal(|ui| {
                let read = ui.small_button("×").clicked();
                ui.add(egui::Label::new(RichText::new(message).color(color)).wrap());
                read
            })
            .inner
        };
        egui::Panel::top("notice")
            .show_separator_line(false)
            .show(ui, |ui| {
                if notice.is_some_and(|notice| line(ui, notice)) {
                    self.notice = None;
                }
                if warning.is_some_and(|warning| line(ui, warning)) {
                    self.warning_is_read = true;
                }
            });
    }

    pub fn center(&mut self, ui: &mut Ui) {
        let text = self.text();
        let page = egui::Frame::new()
            .fill(theme::SLATE)
            .inner_margin(egui::Margin::symmetric(24, 14));
        egui::CentralPanel::default().frame(page).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 22.0;
                let mut chosen = None;
                for (tab, name) in [
                    (Tab::Results, text.tab_results),
                    (Tab::Suggest, text.tab_suggest),
                    (Tab::Sensitivity, text.tab_sensitivity),
                    (Tab::Items, text.tab_items),
                    (Tab::Policies, text.tab_policies),
                    (Tab::Run, text.tab_run),
                ] {
                    let response = theme::tab(ui, self.tab == tab, name);
                    if response.clicked() {
                        self.tab = tab;
                    }
                    if self.tab == tab {
                        chosen = Some(response.rect);
                    }
                }
                if let Some(rect) = chosen {
                    underline(ui, rect);
                }
            });
            ui.add_space(12.0);
            let id = format!("{:?}", self.tab);
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width() - 14.0);
                    let shown = soft::fade(ui.ctx(), "page", self.tab);
                    ui.multiply_opacity(shown);
                    ui.add_space(12.0 * (1.0 - shown));
                    match self.tab {
                        Tab::Results => self.results(ui),
                        Tab::Items => self.items(ui),
                        Tab::Policies => self.policies(ui),
                        Tab::Sensitivity => self.sensitivity(ui),
                        Tab::Suggest => self.suggestions(ui),
                        Tab::Run => self.one_run(ui),
                    }
                });
        });
    }

    /// The explanation, options and start button above an analysis.
    fn analysis_header(
        &mut self,
        ui: &mut Ui,
        hint: &str,
        found_at: Option<u64>,
        options: impl FnOnce(&mut Self, &mut Ui) -> Task,
    ) {
        let text = self.text();
        ui.label(theme::hint(hint));
        ui.horizontal(|ui| {
            let task = options(self, ui);
            let idle = !self.is_analysing();
            if ui
                .add_enabled(idle, theme::strong_button(text.analyse))
                .clicked()
            {
                self.actions.push(Action::Analyse(task));
            }
            if !idle {
                soft::loader(ui, 20.0);
                ui.label(text.working);
            } else if found_at.is_some_and(|revision| revision != self.revision) {
                ui.label(RichText::new(text.outdated).color(theme::UNCLEAR));
            }
        });
        ui.add_space(6.0);
    }
}

/// The line under the chosen tab, which slides from one to the next.
fn underline(ui: &Ui, tab: egui::Rect) {
    let time = 1.5 * ui.style().animation_time;
    let slide = |name: &str, to: f32| {
        let id = ui.scope_id().with(("underline", name));
        ui.ctx().animate_value_with_time(id, to, time)
    };
    let line = egui::Rect::from_x_y_ranges(
        slide("left", tab.left())..=slide("right", tab.right()),
        tab.bottom() - 3.0..=tab.bottom(),
    );
    ui.painter().rect_filled(line, 0, theme::PORTAL);
}

/// A range such as "20% to 35%" in words.
fn range(text: &Text, [low, high]: [Option<f64>; 2], show: impl Fn(f64) -> String) -> String {
    match (low, high) {
        (Some(low), Some(high)) => format!("{} – {}", show(low), show(high)),
        (Some(low), None) => format!("{} {}", text.at_least, show(low)),
        (None, Some(high)) => format!("{} {}", text.at_most, show(high)),
        (None, None) => "–".into(),
    }
}
