//! The strip where the king lives, with the verdict next to it.

use std::time::Duration;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, Color32, FontId, Rect, RichText, Sense, Ui, pos2, vec2};

use balance_mcp_core::Verdict;

use crate::app::App;
use crate::king::{self, King, Scene};
use crate::liquid::Mood;
use crate::soft;
use crate::theme;
use crate::views::readable;

/// The part of the window's height that the scene takes.
const PART: f32 = 0.37;
/// Width of a character of the monospace font, relative to its size.
const LETTER: f32 = 0.602;
/// Letters are larger than their cells: at this size, strokes would be too thin.
const FULLER: f32 = 1.35;

impl App {
    /// The band across the window: verdict and controls, the king at the right.
    pub fn stage(&mut self, ui: &mut Ui) {
        let band = egui::Frame::new().fill(theme::BAND);
        let panel = egui::Panel::top("band").show_separator_line(false);
        panel.frame(band).show(ui, |ui| {
            theme::on_band(ui);
            let width = ui.available_width();
            let (rect, _) =
                ui.allocate_exact_size(vec2(width, self.scene_height(ui) + 18.0), Sense::hover());
            self.background(ui, rect);
            let scene = self.scene_width(ui);
            let left = rect.with_max_x(rect.right() - scene);
            let left = left.shrink2(vec2(24.0, 0.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
                self.headline(ui);
            });
            let right = rect
                .with_min_y(rect.top() + 12.0)
                .with_min_x(rect.right() - scene);
            if self.held_file(ui.ctx()) == Some(true) {
                invite(ui, rect);
            }
            self.notch(ui, rect, space_above(rect.height()));
            // The ground.
            let step = self.row_height(ui);
            let y = right.top() + self.scene_height(ui);
            let mut x = rect.left() + step;
            while x < rect.right() {
                let dot = Rect::from_min_size(pos2(x, y), vec2(2.0, 2.0));
                ui.painter().rect_filled(dot, 0, theme::GROUND);
                x += 1.5 * step;
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| self.scene(ui));
        });
    }

    fn background(&mut self, ui: &Ui, rect: Rect) {
        let mood =
            if self.held_file(ui.ctx()).is_some() || self.is_testing() || self.king.is_leaving() {
                Mood::Testing
            } else {
                Mood::Verdict(self.verdict())
            };
        if self.prefs.animate {
            self.liquid.flow(ui.input(|i| i.time), mood);
        } else {
            self.liquid.stand(mood);
        }
        ui.painter().add(self.liquid.mesh(rect));
    }

    /// Height of a row of characters, twice their width. A whole number of pixels
    /// keeps the rows even.
    fn row_height(&self, ui: &Ui) -> f32 {
        let pixel = 1.0 / ui.ctx().pixels_per_point();
        let height = ui.ctx().content_rect().height() * PART;
        (height / king::HEIGHT as f32 / pixel).round().max(3.0) * pixel
    }

    fn scene_height(&self, ui: &Ui) -> f32 {
        king::HEIGHT as f32 * self.row_height(ui)
    }

    fn scene_width(&self, ui: &Ui) -> f32 {
        king::WIDTH as f32 * self.row_height(ui) / 2.0
    }

    fn scene(&mut self, ui: &mut Ui) {
        let pixel = 1.0 / ui.ctx().pixels_per_point();
        let row = self.row_height(ui);
        let size = vec2(self.scene_width(ui), self.scene_height(ui));
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        response.widget_info(|| {
            let label = if self.is_testing() {
                self.text().testing
            } else {
                ""
            };
            egui::WidgetInfo::labeled(egui::Role::Image, true, label)
        });
        let time = ui.input(|i| i.time);
        let scene = if self.prefs.animate {
            // The colours flow slowly; behind another window they need even less.
            let busy = self.king.is_busy() || self.held_file(ui.ctx()).is_some();
            let wait = match (busy, ui.input(|i| i.focused)) {
                (true, _) => 25,
                (false, true) => 40,
                (false, false) => 250,
            };
            ui.ctx().request_repaint_after(Duration::from_millis(wait));
            self.king.scene(time)
        } else {
            King::new().scene(0.0)
        };
        let origin = pos2(snap(rect.left(), pixel), snap(rect.top(), pixel));
        paint(&ui.painter_at(rect), &scene, origin, row);
    }

    fn headline(&mut self, ui: &mut Ui) {
        let text = self.text();
        ui.add_space(space_above(ui.available_height()));
        let held = self.held_file(ui.ctx());
        let words = match (&self.now, self.verdict()) {
            _ if held == Some(true) => text.drop_here,
            _ if held == Some(false) => text.only_json,
            (None, _) => text.testing,
            (_, None) => text.no_targets,
            (_, Some(Verdict::Pass)) => text.all_met,
            (_, Some(Verdict::Fail)) => text.not_met,
            (_, Some(Verdict::Inconclusive)) => text.unclear,
        };
        let shown = soft::fade(ui.ctx(), "verdict", words);
        let words = RichText::new(words).text_style(egui::TextStyle::Heading);
        ui.scope(|ui| {
            ui.multiply_opacity(shown);
            ui.label(words.size(44.0));
        });
        let details = self.now.as_ref().map(|measured| {
            let report = &measured.report;
            let missed = report.targets.iter().filter(|t| t.verdict == Verdict::Fail);
            let missed: Vec<String> = missed.map(|t| readable(&t.id)).collect();
            let mut line = String::new();
            if !missed.is_empty() {
                line = format!("{} {}. ", text.missed_these, missed.join(", "));
            } else if report.verdict == Some(Verdict::Inconclusive) {
                line = format!("{} ", text.try_more_runs);
            }
            let runs = text.number(report.runs as f64);
            let took = text.number((self.took * 100.0).round() / 100.0);
            format!("{line}{runs} {} {took} s.", text.runs_in)
        });
        let details = match held {
            Some(true) => text.drop_hint.into(),
            Some(false) => String::new(),
            None => details.unwrap_or_default(),
        };
        ui.label(RichText::new(details).size(16.0));
        self.quip(ui);
        ui.add_space(18.0);
        ui.horizontal_wrapped(|ui| self.test_controls(ui));
    }

    /// What the king is doing out there, then his word on the result.
    fn quip(&self, ui: &mut Ui) {
        let language = self.prefs.language;
        let travelling = self.prefs.animate && self.king.is_travelling();
        let words = if travelling || self.is_testing() {
            let (words, left) = self.trip.news(language, ui.input(|i| i.time));
            ui.ctx().request_repaint_after(left);
            words
        } else {
            self.verdict()
                .map_or("", |verdict| self.trip.comment(language, verdict))
        };
        let shown = soft::fade(ui.ctx(), "quip", words);
        ui.scope(|ui| {
            ui.multiply_opacity(shown);
            ui.label(RichText::new(words).size(16.0).color(theme::PORTAL));
        });
    }
}

/// Free height above the verdict, on a band of some height.
fn space_above(height: f32) -> f32 {
    ((height - 188.0) / 2.0).max(4.0)
}

/// A frame of dots that says: here.
fn invite(ui: &Ui, area: Rect) {
    const STEP: f32 = 9.0;
    let frame = area.shrink(10.0);
    let columns = (frame.width() / STEP).round().max(1.0);
    let rows = (frame.height() / STEP).round().max(1.0);
    let dot = |x: f32, y: f32| {
        let at = frame.min + vec2(x / columns * frame.width(), y / rows * frame.height());
        let dot = Rect::from_center_size(at, vec2(4.0, 4.0));
        ui.painter().rect_filled(dot, 0, theme::PORTAL);
    };
    for column in 0..=columns as u32 {
        dot(column as f32, 0.0);
        dot(column as f32, rows);
    }
    for row in 1..rows as u32 {
        dot(0.0, row as f32);
        dot(columns, row as f32);
    }
}

fn snap(value: f32, pixel: f32) -> f32 {
    (value / pixel).round() * pixel
}

fn paint(painter: &egui::Painter, scene: &Scene, origin: egui::Pos2, height: f32) {
    let size = height * FULLER / 2.0 / LETTER;
    // The letters come closer again, so that the columns stay in place.
    let spacing = height / 2.0 * (1.0 - FULLER);
    let format = |color| TextFormat {
        font_id: FontId::monospace(size),
        extra_letter_spacing: spacing,
        color,
        ..Default::default()
    };
    for (i, row) in scene.rows().enumerate() {
        if row.iter().all(Option::is_none) {
            continue;
        }
        let mut job = LayoutJob::default();
        let mut words = String::new();
        let mut color = Color32::TRANSPARENT;
        for glyph in row {
            // Blanks go with whatever is before them.
            let next = glyph.map_or(color, |g| theme::ink(g.ink));
            if next != color {
                job.append(&words, 0.0, format(color));
                words.clear();
                color = next;
            }
            words.push(glyph.map_or(' ', |g| g.letter));
        }
        job.append(&words, 0.0, format(color));
        let galley = painter.layout_job(job);
        painter.galley(
            origin + vec2(0.0, i as f32 * height - (FULLER - 1.0) * height / 2.0),
            galley,
            Color32::WHITE,
        );
    }
}

/// Head and sword of the waiting king as a square icon, in RGBA.
pub fn icon(side: usize) -> Vec<u8> {
    /// First row, and how many are shown.
    const TOP: usize = king::HEIGHT - 39;
    const ROWS: usize = 24;
    let scene = King::new().scene(0.0);
    let rows: Vec<_> = scene.rows().skip(TOP).collect();
    let mut pixels = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for x in 0..side {
            let glyph = rows
                .get(y * ROWS / side)
                .and_then(|row| *row.get(x * 2 * ROWS / side)?);
            let color = glyph.map_or(theme::BAND, |g| theme::ink(g.ink));
            pixels.extend(color.to_array());
        }
    }
    pixels
}
