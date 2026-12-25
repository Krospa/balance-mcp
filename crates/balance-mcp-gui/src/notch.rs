//! The title bar sags into the paint like a heavy drop. It shows where a model can
//! be dropped, grows when one comes near, and opens the file dialog on a click.

use eframe::egui::{
    self, Color32, CursorIcon, FontId, Id, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui, lerp, pos2,
    vec2,
};

use crate::app::{Action, App};
use crate::theme;

/// How far it hangs down, in window points.
const DEPTH: f32 = 34.0;
/// How far it hangs down with a model above the window, where there is room.
const REACHING: f32 = 58.0;
/// Width of the slope on each side.
const SLOPE: f32 = 46.0;
/// Seconds that it takes to grow.
const GROWING: f32 = 0.35;
/// Seconds from one falling drop to the next.
const ROUND: f64 = 7.0;
/// Seconds of a round in which a drop gathers, and in which it falls.
const GATHERING: f32 = 1.6;
const FALLING: f32 = 0.7;
/// How far a gathering drop pulls the edge down, and how far it falls.
const PULL: f32 = 11.0;
const FALL: f32 = 46.0;

pub fn id() -> Id {
    Id::unique("notch")
}

/// The lower edge at a moment.
#[derive(Debug, Clone, Copy)]
struct Edge {
    /// Half of the part that hangs down evenly.
    half: f32,
    depth: f32,
    /// How far a drop in the middle pulls it further down.
    pull: f32,
}

impl Edge {
    /// How far it hangs down at a distance from the middle.
    fn at(self, x: f32) -> f32 {
        let part = ((self.half + SLOPE - x.abs()) / SLOPE).clamp(0.0, 1.0);
        let even = self.depth * part * part * (3.0 - 2.0 * part);
        even + self.pull * (-(x / 9.0).powi(2)).exp()
    }

    fn mesh(self, top: Pos2, pixel: f32) -> Mesh {
        let reach = (self.half + SLOPE).ceil();
        let mut mesh = Mesh::default();
        for column in 0..=(2.0 * reach) as u32 {
            let x = column as f32 - reach;
            let y = self.at(x);
            // The soft pixel at the edge is as wide on a slope as on level ground.
            let slope = self.at(x + 0.5) - self.at(x - 0.5);
            let soft = pixel * slope.hypot(1.0);
            mesh.colored_vertex(top + vec2(x, 0.0), theme::BAR);
            mesh.colored_vertex(top + vec2(x, y), theme::BAR);
            mesh.colored_vertex(top + vec2(x, y + soft), Color32::TRANSPARENT);
            if column > 0 {
                let a = 3 * (column - 1);
                for i in [a, a + 1] {
                    mesh.add_triangle(i, i + 1, i + 3);
                    mesh.add_triangle(i + 1, i + 3, i + 4);
                }
            }
        }
        mesh
    }
}

/// How far the edge is pulled down, and how far the drop has fallen, from 0 to 1.
fn drip(time: f64) -> (f32, Option<f32>) {
    let time = time.rem_euclid(ROUND) as f32;
    if time < GATHERING {
        let part = time / GATHERING;
        return (PULL * part * part, None);
    }
    // The edge springs back and comes to rest.
    let since = time - GATHERING;
    let back = PULL * (-since * 6.0).exp() * (since * 14.0).cos();
    let fallen = since / FALLING;
    (back, (fallen < 1.0).then_some(fallen))
}

impl App {
    /// Hangs from the top of `band`. `room` is what is free above the words.
    pub fn notch(&mut self, ui: &Ui, band: Rect, room: f32) {
        let ctx = ui.ctx();
        let held = self.held_file(ctx) == Some(true);
        let seconds = if self.prefs.animate { GROWING } else { 0.0 };
        let grown = ctx.animate_bool_with_time(id().with("held"), held, seconds);
        let grown = egui::emath::easing::cubic_out(grown);

        let words = self.text().drop_short;
        let font = FontId::proportional(14.0);
        let words = ui
            .painter()
            .layout_no_wrap(words.into(), font, Color32::PLACEHOLDER);
        // An arrow, a gap and the words.
        let inner = 14.0 + 8.0 + words.size().x;
        let half = inner / 2.0 + lerp(0.0..=18.0, grown);
        let top = band.center_top();
        let body = Rect::from_center_size(top, vec2(2.0 * half + SLOPE, 2.0 * DEPTH));
        let response = ui.interact(body.intersect(band), id(), Sense::click());
        let label = self.text().open_hint;
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let response = response
            .on_hover_text(label)
            .on_hover_cursor(CursorIcon::PointingHand);
        if response.clicked() {
            self.actions.push(Action::PickFile);
        }
        let lit = response.hovered() || response.has_focus();
        let lit = ctx.animate_bool(id().with("lit"), lit);

        // A drop that is looked at in passing should not stutter.
        let time = ctx.input(|i| i.time);
        let drips = self.prefs.animate && !held && ctx.input(|i| i.focused);
        let (pull, fallen) = if drips { drip(time) } else { (0.0, None) };
        let reaching = REACHING.min(room).max(DEPTH);
        let edge = Edge {
            half,
            depth: lerp(DEPTH..=reaching, grown) + 3.0 * lit,
            pull,
        };
        let painter = ui.painter().with_clip_rect(band);
        let pixel = 1.0 / ctx.pixels_per_point();
        painter.add(edge.mesh(top, pixel));
        if let Some(fallen) = fallen {
            let y = edge.depth + PULL + FALL * fallen * fallen;
            let color = theme::BAR.gamma_multiply(1.0 - fallen.powi(3));
            painter.circle_filled(top + vec2(0.0, y), 5.0 - 2.0 * fallen, color);
        }

        let color = theme::ASH
            .lerp_to_gamma(theme::BONE, lit)
            .lerp_to_gamma(theme::PORTAL, grown);
        let middle = top + vec2(-inner / 2.0, edge.depth / 2.0);
        // With a model in sight the arrow nods towards the paint.
        let nod = if self.prefs.animate {
            3.0 * grown * (time as f32 * 7.0).sin()
        } else {
            0.0
        };
        arrow(&painter, middle + vec2(7.0, nod), Stroke::new(1.6, color));
        let at = middle + vec2(22.0, -words.size().y / 2.0);
        painter.galley(at, words, color);
    }
}

/// Points down, into a tray.
fn arrow(painter: &egui::Painter, at: Pos2, stroke: Stroke) {
    let point = |x: f32, y: f32| pos2(at.x + x, at.y + y);
    let line = |points: Vec<Pos2>| painter.add(Shape::line(points, stroke));
    line(vec![point(0.0, -6.0), point(0.0, 2.5)]);
    line(vec![point(-3.5, -1.0), point(0.0, 2.5), point(3.5, -1.0)]);
    line(vec![
        point(-6.0, 2.5),
        point(-6.0, 6.0),
        point(6.0, 6.0),
        point(6.0, 2.5),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_meets_the_title_bar_without_a_step() {
        let edge = Edge {
            half: 50.0,
            depth: DEPTH,
            pull: PULL,
        };
        assert_eq!(edge.at(0.0), DEPTH + PULL);
        assert!(edge.at(50.0 + SLOPE).abs() < 0.001);
        for x in 0..100 {
            let step = edge.at(x as f32) - edge.at(x as f32 + 1.0);
            assert!((-0.001..2.0).contains(&step), "{step} at {x}");
        }
    }

    #[test]
    fn a_drop_gathers_lets_go_and_the_edge_comes_to_rest() {
        let gathering = f64::from(GATHERING);
        assert_eq!(drip(0.0), (0.0, None));
        let (before, falling) = drip(gathering - 0.01);
        assert!(falling.is_none());
        let (after, falling) = drip(gathering + 0.001);
        assert!(falling.is_some());
        assert!((before - after).abs() < 0.5);
        let (rest, falling) = drip(ROUND - 0.01);
        assert!(rest.abs() < 0.01 && falling.is_none());
    }
}
