//! Targets and charts.

use balance_mcp_core::TargetReport;
use eframe::egui::{Color32, ComboBox, RichText, Sense, Ui, vec2};
use egui_plot::GridMark;

use super::dots::{self, Columns, Scale};
use super::numbers::readable;
use super::range;
use crate::app::App;
use crate::jobs::Measured;
use crate::soft;
use crate::text::Text;
use crate::theme;

const BINS: usize = 36;
const CHART_ROWS: usize = 14;

/// Histograms of a metric before and after, over the same bins.
#[derive(Debug)]
pub struct Spread {
    metric: usize,
    low: f64,
    width: f64,
    now: Vec<f64>,
    before: Vec<f64>,
}

impl Spread {
    fn new(metric: usize, now: &[f64], before: &[f64]) -> Self {
        let all = || now.iter().chain(before);
        let low = all().copied().fold(f64::INFINITY, f64::min);
        let high = all().copied().fold(f64::NEG_INFINITY, f64::max);
        let width = if high > low {
            (high - low) / BINS as f64
        } else {
            1.0
        };
        let shares = |values: &[f64]| {
            let mut bins = vec![0.0; BINS];
            for value in values {
                let bin = ((value - low) / width) as usize;
                bins[bin.min(BINS - 1)] += 1.0 / values.len() as f64;
            }
            bins
        };
        let (now, before) = (shares(now), shares(before));
        Self {
            metric,
            low,
            width,
            now,
            before,
        }
    }
}

impl App {
    pub fn results(&mut self, ui: &mut Ui) {
        let text = self.text();
        let Some(now) = self.now.take() else {
            soft::loader(ui, 36.0);
            return;
        };
        let edited = self.document.is_edited();
        let before = self.baseline.take();
        let shown = before.as_deref().filter(|_| edited);

        for target in &now.report.targets {
            let old = shown.and_then(|b| b.report.targets.iter().find(|t| t.id == target.id));
            let summary = self
                .document
                .about
                .targets
                .iter()
                .find(|t| t.id == target.id);
            let measure = summary.map_or("", |s| s.measure.as_str());
            let is_share = measure.starts_with("share of");
            target_row(ui, text, target, old, measure, is_share);
        }
        ui.add_space(14.0);
        ui.columns(2, |columns| {
            outcomes(&mut columns[0], text, &now, shown);
            curve(
                &mut columns[1],
                text,
                &now,
                shown,
                &self.document.about.time_unit,
            );
        });
        ui.add_space(14.0);
        self.spread(ui, &now, shown);
        if shown.is_some() {
            ui.horizontal(|ui| {
                dots::key(ui, theme::PORTAL, text.gained);
                ui.add_space(12.0);
                dots::key(ui, theme::LOST, text.lost);
            });
        }
        self.now = Some(now);
        self.baseline = before;
    }

    fn spread(&mut self, ui: &mut Ui, now: &Measured, before: Option<&Measured>) {
        let text = self.text();
        let metrics = &now.report.metrics;
        if metrics.is_empty() {
            return;
        }
        let index = self.view.metric.min(metrics.len() - 1);
        ui.horizontal(|ui| {
            let label = ui.label(RichText::new(text.spread).strong());
            let name = metrics.get_index(index).map_or("", |m| m.0.as_str());
            let list = ComboBox::from_id_salt("metric")
                .selected_text(readable(name))
                .show_ui(ui, |ui| {
                    for (i, name) in metrics.keys().enumerate() {
                        ui.selectable_value(&mut self.view.metric, i, readable(name));
                    }
                });
            list.response.labelled_by(label.id);
        });
        let stale = |s: &Spread| s.metric != index;
        if self.view.spread.as_ref().is_none_or(stale) {
            let old = before.map_or(&[][..], |b| b.values.get(index).map_or(&[], |v| v));
            self.view.spread = Some(Spread::new(index, &now.values[index], old));
        }
        let Some((_, m)) = metrics.get_index(index) else {
            return;
        };
        let old = before
            .and_then(|b| b.report.metrics.get_index(index))
            .map(|m| m.1);
        ui.horizontal_wrapped(|ui| {
            for (label, value, old) in [
                (text.worst_tenth, m.p10, old.map(|o| o.p10)),
                (text.typical, m.p50, old.map(|o| o.p50)),
                (text.mean, m.mean, old.map(|o| o.mean)),
                (text.best_tenth, m.p90, old.map(|o| o.p90)),
            ] {
                ui.label(theme::hint(label));
                ui.label(RichText::new(text.number(value)).strong());
                if let Some(old) = old.filter(|o| *o != value) {
                    ui.label(theme::hint(&format!("({} {})", text.was, text.number(old))));
                }
                ui.add_space(10.0);
            }
        });
        if let Some(spread) = &self.view.spread {
            histogram(ui, text, spread);
        }
    }
}

fn target_row(
    ui: &mut Ui,
    text: &Text,
    target: &TargetReport,
    old: Option<&TargetReport>,
    measure: &str,
    is_share: bool,
) {
    let show = |value: f64| {
        if is_share {
            text.percentage(value)
        } else {
            text.number(value)
        }
    };
    let color = theme::verdict(target.verdict);
    ui.horizontal(|ui| {
        ui.allocate_ui(vec2(250.0, 40.0), |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.set_width(250.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(readable(&target.id)).strong())
                        .on_hover_text(measure);
                    ui.label(RichText::new(theme::verdict_word(text, target.verdict)).color(color));
                });
                let wanted = format!("{} {}", text.wanted, range(text, target.range, show));
                let item = target.item.as_ref();
                let item = item.map_or(String::new(), |i| {
                    format!(" · {} {}", text.decided_by, readable(i))
                });
                ui.label(theme::hint(&(wanted + &item)));
            });
        });
        ui.allocate_ui(vec2(110.0, 40.0), |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.set_width(110.0);
                let value = target.value.map_or(text.no_value.into(), show);
                ui.label(RichText::new(value).size(19.0).color(theme::BONE));
                if let Some(old) = old
                    .and_then(|o| o.value)
                    .filter(|o| Some(*o) != target.value)
                {
                    ui.label(theme::hint(&format!("{} {}", text.was, show(old))));
                }
            });
        });
        gauge(ui, target, old, color);
    });
    ui.add_space(4.0);
}

/// The wanted range as a band, the value with its interval on top.
fn gauge(ui: &mut Ui, target: &TargetReport, old: Option<&TargetReport>, color: Color32) {
    let size = vec2(ui.available_width().max(60.0), 40.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let (Some(value), Some(ci)) = (target.value, target.ci95) else {
        return;
    };
    let old = old.and_then(|o| o.value);
    let points = target
        .range
        .into_iter()
        .flatten()
        .chain([value, ci[0], ci[1]])
        .chain(old);
    let low = points.clone().fold(f64::INFINITY, f64::min);
    let high = points.fold(f64::NEG_INFINITY, f64::max);
    // Room at both sides, more where the range has no limit.
    let span = (high - low).max(value.abs() * 0.1).max(1e-9);
    let scale = Scale {
        low: low - span * 0.25,
        high: high + span * 0.25,
        wanted: target.range,
        value,
        ci95: ci,
        old,
        color,
    };
    let top = rect.center().y - Scale::HEIGHT / 2.0;
    scale.paint(ui, rect.with_min_y(top));
}

fn outcomes(ui: &mut Ui, text: &Text, now: &Measured, before: Option<&Measured>) {
    ui.label(RichText::new(text.outcomes).strong());
    let shares = now.report.outcomes.values().map(|s| s.share);
    dots::field(ui, CHART_ROWS, shares);
    ui.horizontal_wrapped(|ui| {
        for (i, (name, share)) in now.report.outcomes.iter().enumerate() {
            dots::key(ui, dots::kind(i), &readable(name));
            ui.label(RichText::new(text.percentage(share.share)).strong());
            if let Some(old) = before.and_then(|b| b.report.outcomes.get(name)) {
                let old = text.percentage(old.share);
                ui.label(theme::hint(&format!("{} {old}", text.was)));
            }
            ui.add_space(12.0);
        }
    });
}

/// About `count` round numbers between two bounds.
pub fn ticks((low, high): (f64, f64), count: f64) -> Vec<GridMark> {
    let rough = (high - low) / count;
    if !(rough.is_finite() && rough > 0.0) {
        return Vec::new();
    }
    let power = 10_f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].map(|m| m * power);
    let step = step.into_iter().find(|s| *s >= rough).unwrap_or(rough);
    let mark = |i: i64| GridMark {
        value: i as f64 * step,
        step_size: step,
    };
    ((low / step).ceil() as i64..=(high / step).floor() as i64)
        .map(mark)
        .collect()
}

/// Marks along the bottom, as a part of the width.
fn across(text: &Text, low: f64, high: f64, unit: &str) -> Vec<(f32, String)> {
    let marks = ticks((low, high), 6.0).into_iter();
    let marks = marks.map(|m| ((m.value - low) / (high - low), text.number(m.value)));
    marks
        // A label at the very edge would be cut off.
        .filter(|(part, _)| *part < 0.97)
        .map(|(part, label)| (part as f32, format!("{label} {unit}").trim_end().into()))
        .collect()
}

fn curve(ui: &mut Ui, text: &Text, now: &Measured, before: Option<&Measured>, unit: &str) {
    ui.label(RichText::new(text.still_running).strong());
    let Some(end) = now.report.still_running.last().map(|p| p.0) else {
        return;
    };
    let count = dots::columns(ui.available_width() - 44.0);
    let time = |i: usize| end * (i as f64 + 0.5) / count as f64;
    let shares = |m: &Measured| -> Vec<f64> {
        let points = &m.report.still_running;
        (0..count).map(|i| share_at(points, time(i))).collect()
    };
    let now = shares(now);
    let (response, under) = Columns {
        rows: CHART_ROWS,
        top: 1.0,
        before: &before.map(shares).unwrap_or_default(),
        now: &now,
        across: across(text, 0.0, end, unit),
        upwards: [0.0, 0.5, 1.0].map(|v| (v, text.percentage(v))).into(),
    }
    .show(ui);
    if let Some(i) = under {
        let share = text.percentage(now[i]);
        response.on_hover_text(format!("{} {unit}: {share}", text.number(time(i).round())));
    }
}

/// The share of runs still going at a time, on straight lines between points.
fn share_at(points: &[(f64, f64)], time: f64) -> f64 {
    let mut last = (0.0, 1.0);
    for point in points {
        if point.0 >= time {
            let part = (time - last.0) / (point.0 - last.0).max(1e-12);
            return last.1 + (point.1 - last.1) * part;
        }
        last = *point;
    }
    last.1
}

fn histogram(ui: &mut Ui, text: &Text, spread: &Spread) {
    let highest = spread.now.iter().chain(&spread.before);
    let top = highest.copied().fold(0.0, f64::max).max(1e-9);
    let high = spread.low + spread.width * BINS as f64;
    let before: &[f64] = if spread.before.iter().any(|b| *b > 0.0) {
        &spread.before
    } else {
        &[]
    };
    let marks = ticks((0.0, top), 3.0).into_iter();
    let (response, under) = Columns {
        rows: 16,
        top,
        now: &spread.now,
        before,
        across: across(text, spread.low, high, ""),
        upwards: marks.map(|m| (m.value, text.percentage(m.value))).collect(),
    }
    .show(ui);
    if let Some(i) = under {
        let edge = |i: usize| text.number(spread.low + spread.width * i as f64);
        let share = text.percentage(spread.now[i]);
        response.on_hover_text(format!("{} – {}: {share}", edge(i), edge(i + 1)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spread_counts_every_run_once() {
        let spread = Spread::new(0, &[1.0, 2.0, 3.0, 9.0], &[0.0]);
        assert!((spread.now.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert_eq!((spread.now[BINS - 1], spread.before[0]), (0.25, 1.0));
        // All values alike must not divide by zero.
        let flat = Spread::new(0, &[5.0, 5.0], &[]);
        assert_eq!(flat.now[0], 1.0);
    }

    #[test]
    fn shares_are_read_between_points() {
        let points = [(10.0, 0.8), (20.0, 0.4)];
        let at = |t| share_at(&points, t);
        assert_eq!((at(0.0), at(5.0), at(15.0)), (1.0, 0.9, 0.6000000000000001));
        assert_eq!(at(99.0), 0.4);
    }

    #[test]
    fn ticks_are_round() {
        let values = |a, b| {
            ticks((a, b), 5.0)
                .iter()
                .map(|m| m.value)
                .collect::<Vec<_>>()
        };
        assert_eq!(values(-20.0, 910.0), [0.0, 200.0, 400.0, 600.0, 800.0]);
        assert!(values(1.0, 1.0).is_empty());
    }
}
