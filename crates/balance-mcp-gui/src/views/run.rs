//! One run, step by step.

use balance_mcp_core::{Event, Trace};
use eframe::egui::{Color32, RichText, Ui};
use egui_plot::{Line, Plot, PlotPoints};

use super::numbers::readable;
use super::results::ticks;
use crate::app::{Action, App};
use crate::jobs::Task;
use crate::theme;

const COLORS: [Color32; 10] = [
    Color32::from_rgb(140, 190, 214),
    theme::CAPE,
    theme::PORTAL,
    theme::UNCLEAR,
    Color32::from_rgb(150, 200, 96),
    theme::BONE,
    Color32::from_rgb(176, 148, 232),
    Color32::from_rgb(232, 148, 190),
    Color32::from_rgb(112, 152, 236),
    Color32::from_rgb(178, 142, 104),
];

/// The colour of a line, which its checkbox shares.
fn color(line: usize) -> Color32 {
    COLORS[line % COLORS.len()]
}

impl App {
    pub fn one_run(&mut self, ui: &mut Ui) {
        let text = self.text();
        ui.label(theme::hint(text.run_hint));
        let mut wanted = None;
        ui.horizontal(|ui| {
            let label = ui.label(text.run_number);
            let last = self.prefs.runs.saturating_sub(1) as u64;
            ui.add(eframe::egui::DragValue::new(&mut self.view.run).range(0..=last))
                .labelled_by(label.id);
            if ui.add(theme::strong_button(text.show)).clicked() {
                wanted = Some(self.view.run);
            }
        });
        if let Some(measured) = &self.now {
            for (name, metric) in &measured.report.metrics {
                ui.horizontal(|ui| {
                    ui.label(theme::hint(&readable(name)));
                    for (label, runs) in [
                        (text.lowest, &metric.lowest_runs),
                        (text.highest, &metric.highest_runs),
                    ] {
                        ui.label(theme::hint(label));
                        for run in runs {
                            if ui.link(format!("#{run}")).clicked() {
                                wanted = Some(*run);
                            }
                        }
                    }
                });
            }
        }
        if let Some(run) = wanted {
            self.view.run = run;
            self.actions.push(Action::Analyse(Task::Inspect { run }));
        }
        let Some(found) = self.findings.trace.take() else {
            return;
        };
        if found.revision != self.revision {
            ui.label(RichText::new(text.outdated).color(theme::UNCLEAR));
        }
        self.trace(ui, &found.value);
        self.findings.trace = Some(found);
    }

    fn trace(&mut self, ui: &mut Ui, trace: &Trace) {
        let text = self.text();
        let unit = self.document.about.time_unit.clone();
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("#{}", trace.run)).strong());
            ui.label(format!("{}: {}", text.ended, readable(&trace.outcome)));
            ui.label(theme::hint(&format!("{} {unit}", text.number(trace.time))));
            for (name, value) in &trace.metrics {
                ui.label(theme::hint(&format!(
                    "{} {}",
                    readable(name),
                    text.number(*value)
                )));
            }
        });
        let columns = &trace.samples.columns;
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::hint(text.lines));
            for (i, name) in columns.iter().skip(1).enumerate() {
                let mut on = !self.view.hidden.contains(name);
                let label = RichText::new(readable(name)).color(color(i));
                if ui.checkbox(&mut on, label).changed() {
                    if on {
                        self.view.hidden.remove(name);
                    } else {
                        self.view.hidden.insert(name.clone());
                    }
                }
            }
        });
        Plot::new("trace")
            .height(220.0)
            .allow_scroll(false)
            .show_background(false)
            .grid_color(theme::LINE)
            .x_grid_spacer(|input| ticks(input.bounds, 8.0))
            .y_grid_spacer(|input| ticks(input.bounds, 5.0))
            .x_axis_formatter(|mark, _| text.number(mark.value))
            .y_axis_formatter(|mark, _| text.number(mark.value))
            .x_axis_label(theme::hint(&unit))
            .show(ui, |plot| {
                for (i, name) in columns.iter().enumerate().skip(1) {
                    if self.view.hidden.contains(name) {
                        continue;
                    }
                    let points: PlotPoints = trace
                        .samples
                        .rows
                        .iter()
                        .map(|row| [row[0], row[i]])
                        .collect();
                    let line = Line::new(readable(name), points);
                    plot.line(line.color(color(i - 1)).width(1.8));
                }
            });
        if trace.events.is_empty() {
            return;
        }
        ui.label(RichText::new(text.choices).strong());
        for event in &trace.events {
            ui.horizontal_wrapped(|ui| match event {
                Event::Offer {
                    t, options, picked, ..
                } => {
                    ui.label(theme::hint(&format!("{} {unit}", text.number(*t))));
                    ui.label(format!("{} {}", text.took, readable(picked)));
                    let others: Vec<String> = options
                        .iter()
                        .filter(|o| *o != picked)
                        .map(|o| readable(o))
                        .collect();
                    if !others.is_empty() {
                        let others = format!("{} {}", text.instead_of, others.join(", "));
                        ui.label(theme::hint(&others));
                    }
                }
                Event::Purchase {
                    t,
                    upgrade,
                    level,
                    cost,
                    ..
                } => {
                    ui.label(theme::hint(&format!("{} {unit}", text.number(*t))));
                    ui.label(format!("{} {} {level}", text.bought, readable(upgrade)));
                    ui.label(theme::hint(&format!("−{}", text.number(*cost))));
                }
                Event::Table { t, table, row } => {
                    ui.label(theme::hint(&format!("{} {unit}", text.number(*t))));
                    let stage = format!("{}: {} {}", readable(table), text.stage, row + 1);
                    ui.label(RichText::new(stage).color(theme::ASH));
                }
            });
        }
    }
}
