//! Charts made of small square dots.

use eframe::egui::{
    Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Ui, pos2, vec2,
};

use crate::theme;

/// Distance between two dots.
pub const PITCH: f32 = 6.0;
const SIZE: f32 = 5.0;
/// Room for the labels at the left and below.
const GUTTER: f32 = 44.0;
const FOOT: f32 = 20.0;

/// Colours that keep neighbouring outcomes apart, whatever they mean.
const KINDS: [Color32; 5] = [
    theme::BONE,
    Color32::from_rgb(112, 125, 119),
    theme::PORTAL,
    Color32::from_rgb(201, 164, 96),
    Color32::from_rgb(70, 80, 75),
];

pub fn kind(index: usize) -> Color32 {
    KINDS[index % KINDS.len()]
}

/// How many dots fit in a width.
pub fn columns(width: f32) -> usize {
    (width / PITCH).max(1.0) as usize
}

struct Dots {
    origin: Pos2,
    mesh: Mesh,
}

impl Dots {
    fn new(origin: Pos2) -> Self {
        Self {
            origin,
            mesh: Mesh::default(),
        }
    }

    /// Rows count downwards.
    fn add(&mut self, column: usize, row: usize, color: Color32) {
        let at = self.origin + vec2(column as f32, row as f32) * PITCH;
        self.mesh
            .add_colored_rect(Rect::from_min_size(at, vec2(SIZE, SIZE)), color);
    }

    fn paint(self, painter: &Painter) {
        painter.add(Shape::mesh(self.mesh));
    }
}

/// A chart of columns that compares the saved version with the one being tried.
pub struct Columns<'a> {
    pub rows: usize,
    /// Value at the top.
    pub top: f64,
    pub now: &'a [f64],
    /// As long as `now`, or empty.
    pub before: &'a [f64],
    /// Position from 0 to 1 and label.
    pub across: Vec<(f32, String)>,
    pub upwards: Vec<(f64, String)>,
}

impl Columns<'_> {
    /// The values share all columns of dots that fit. Also returns the value
    /// under the pointer.
    pub fn show(self, ui: &mut Ui) -> (Response, Option<usize>) {
        let count = self.now.len().max(1);
        let wide = columns(ui.available_width() - GUTTER).max(count);
        let field = vec2(wide as f32, self.rows as f32) * PITCH;
        let (rect, response) = ui.allocate_exact_size(field + vec2(GUTTER, FOOT), Sense::hover());
        let origin = rect.min + vec2(GUTTER, 0.0);
        let height = |value: f64| (value / self.top * self.rows as f64).round() as usize;
        let mut dots = Dots::new(origin);
        for (i, now) in self.now.iter().enumerate() {
            let now = height(*now);
            let before = self.before.get(i).map_or(now, |b| height(*b));
            for up in 0..self.rows {
                let color = match (up < now, up < before) {
                    (true, true) => theme::BONE,
                    (true, false) => theme::PORTAL,
                    (false, true) => theme::LOST,
                    (false, false) => theme::OFF,
                };
                for column in i * wide / count..(i + 1) * wide / count {
                    dots.add(column, self.rows - 1 - up, color);
                }
            }
        }
        let painter = ui.painter();
        dots.paint(painter);
        let font = FontId::proportional(12.0);
        for (value, label) in self.upwards {
            let y = origin.y + field.y * (1.0 - value / self.top) as f32;
            let y = y.clamp(origin.y + 6.0, origin.y + field.y - 6.0);
            let at = pos2(origin.x - 8.0, y);
            painter.text(at, Align2::RIGHT_CENTER, label, font.clone(), theme::ASH);
        }
        for (part, label) in self.across {
            let at = pos2(origin.x + part * field.x, origin.y + field.y + 4.0);
            painter.text(at, Align2::CENTER_TOP, label, font.clone(), theme::ASH);
        }
        let under = response.hover_pos().and_then(|at| {
            let part = (at.x - origin.x) / field.x;
            (0.0..1.0)
                .contains(&part)
                .then_some((part * count as f32) as usize)
        });
        (response, under)
    }
}

/// All runs as one field of dots, coloured by how they ended.
pub fn field(ui: &mut Ui, rows: usize, shares: impl Iterator<Item = f64>) {
    let count = columns(ui.available_width());
    let size = vec2(count as f32, rows as f32) * PITCH;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut dots = Dots::new(rect.min);
    let total = count * rows;
    let (mut next, mut reached) = (0, 0.0);
    for (i, share) in shares.enumerate() {
        reached += share;
        let end = ((reached * total as f64).round() as usize).min(total);
        for dot in next..end {
            dots.add(dot / rows, dot % rows, kind(i));
        }
        next = end;
    }
    dots.paint(ui.painter());
}

/// A scale with the wanted range, the measured value and its uncertainty.
pub struct Scale {
    pub low: f64,
    pub high: f64,
    pub wanted: [Option<f64>; 2],
    pub value: f64,
    pub ci95: [f64; 2],
    pub old: Option<f64>,
    pub color: Color32,
}

impl Scale {
    pub const HEIGHT: f32 = 5.0 * PITCH;

    pub fn paint(&self, ui: &Ui, rect: Rect) {
        let count = columns(rect.width());
        let at = |v: f64| {
            let part = (v - self.low) / (self.high - self.low);
            ((part * count as f64) as usize).min(count - 1)
        };
        let from = self.wanted[0].map_or(0, at);
        let to = self.wanted[1].map_or(count - 1, at);
        let sure = at(self.ci95[0])..=at(self.ci95[1]);
        let mut dots = Dots::new(rect.min);
        for column in 0..count {
            let base = if (from..=to).contains(&column) {
                theme::WANTED
            } else {
                theme::OFF
            };
            for row in 1..4 {
                let measured = row == 2 && sure.contains(&column);
                dots.add(column, row, if measured { self.color } else { base });
            }
        }
        let mut post = |value: f64, color: Color32| {
            for row in 0..5 {
                dots.add(at(value), row, color);
            }
        };
        if let Some(old) = self.old {
            post(old, theme::ASH);
        }
        post(self.value, self.color);
        dots.paint(ui.painter());
    }
}

/// A bar of dots between two positions, over a row of faint ones.
pub fn bar(ui: &Ui, rect: Rect, from: f32, to: f32, color: Color32) {
    let mut dots = Dots::new(rect.min);
    let at = |x: f32| ((x - rect.left()) / PITCH).round().max(0.0) as usize;
    let (from, to) = (from.min(to), from.max(to));
    // Small is not the same as nothing.
    let least = usize::from(to - from > 0.3);
    let filled = at(from)..at(to).max(at(from) + least);
    for column in 0..columns(rect.width()) {
        let color = if filled.contains(&column) {
            color
        } else {
            theme::OFF
        };
        for row in 0..columns(rect.height()) {
            dots.add(column, row, color);
        }
    }
    dots.paint(ui.painter());
}

/// A dot in front of the words that explain its colour.
pub fn key(ui: &mut Ui, color: Color32, words: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(11.0, 11.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, color);
    ui.label(words);
}
