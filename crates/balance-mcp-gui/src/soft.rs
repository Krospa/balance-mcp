//! Soft changes: light that comes and goes under the pointer, content that fades
//! in, and squares that fill while work goes on.

use std::time::Duration;

use eframe::egui::{
    Color32, Context, CursorIcon, Id, LayerId, Rect, Response, Sense, Ui, Vec2, vec2,
};

use crate::theme;

/// Seconds that menus, dialogs and light take.
const QUICK: f32 = 0.16;
/// Seconds that a new page takes.
const PAGE: f32 = 0.28;
/// Larger areas that can be clicked, such as the title bar, are not buttons.
const LARGEST_BUTTON: Vec2 = vec2(600.0, 48.0);

/// Turns all of this on or off.
pub fn set_enabled(ctx: &Context, enabled: bool) {
    let time = if enabled { QUICK } else { 0.0 };
    if ctx.global_style().animation_time != time {
        ctx.all_styles_mut(|style| style.animation_time = time);
    }
}

fn is_enabled(ctx: &Context) -> bool {
    ctx.global_style().animation_time > 0.0
}

/// How visible something is, from 0 to 1, after `content` has changed.
pub fn fade<T>(ctx: &Context, id: &str, content: T) -> f32
where
    T: Clone + PartialEq + Send + Sync + 'static,
{
    if !is_enabled(ctx) {
        return 1.0;
    }
    let now = ctx.input(|i| i.time);
    let id = Id::unique(id);
    let since = ctx.data_mut(|data| {
        // What is there from the start needs no introduction.
        let first = (content.clone(), f64::NEG_INFINITY);
        let state = data.get_temp_mut_or_insert_with(id, || first);
        if state.0 != content {
            *state = (content, now);
        }
        state.1
    });
    let part = ((now - since) as f32 / PAGE).clamp(0.0, 1.0);
    if part < 1.0 {
        ctx.request_repaint();
    }
    1.0 - (1.0 - part).powi(3)
}

/// Light on buttons and the like.
#[derive(Debug, Default)]
pub struct Light {
    lit: Vec<Lit>,
}

#[derive(Debug, Clone, Copy)]
struct Lit {
    id: Id,
    layer: LayerId,
    rect: Rect,
    strength: f32,
}

impl Light {
    /// Call it after everything else, so that the light lies on top.
    pub fn shine(&mut self, ctx: &Context) {
        let words = ctx.output(|o| o.cursor_icon) == CursorIcon::Text;
        let mut under: Vec<Id> = Vec::new();
        if !words {
            ctx.interaction_snapshot(|now| under.extend(now.hovered.iter().chain(&now.dragged)));
        }
        let pressed = ctx.input(|i| i.pointer.primary_down());
        let passed = ctx.input(|i| i.stable_dt).min(0.1);
        let part = if is_enabled(ctx) {
            1.0 - (-passed * 3.0 / QUICK).exp()
        } else {
            1.0
        };
        let places = |id: Id| {
            ctx.viewport(|view| {
                let widget = view.this_pass.widgets.get(id)?;
                let is_button = widget.enabled
                    // It has a shape and a light of its own.
                    && id != crate::notch::id()
                    && widget.sense.senses_click()
                    && widget.rect.width() <= LARGEST_BUTTON.x
                    && widget.rect.height() <= LARGEST_BUTTON.y;
                is_button.then_some((widget.layer_id, widget.interact_rect))
            })
        };
        for &id in &under {
            if self.lit.iter().all(|lit| lit.id != id)
                && let Some((layer, rect)) = places(id)
            {
                self.lit.push(Lit {
                    id,
                    layer,
                    rect,
                    strength: 0.0,
                });
            }
        }
        let mut moving = false;
        self.lit.retain_mut(|lit| {
            // Gone from the window, so there is nothing left to shine on.
            let Some((layer, rect)) = places(lit.id) else {
                return false;
            };
            (lit.layer, lit.rect) = (layer, rect);
            let goal = match (under.contains(&lit.id), pressed) {
                (true, true) => 0.2,
                (true, false) => 0.11,
                (false, _) => 0.0,
            };
            lit.strength += (goal - lit.strength) * part;
            if (goal - lit.strength).abs() < 0.004 {
                lit.strength = goal;
            } else {
                moving = true;
            }
            lit.strength > 0.0
        });
        for lit in &self.lit {
            let color = Color32::WHITE.gamma_multiply(lit.strength);
            let painter = ctx.layer_painter(lit.layer);
            painter.rect_filled(lit.rect, 2, color);
        }
        if moving {
            ctx.request_repaint();
        }
    }
}

const CELLS: usize = 9;
/// Seconds between one square and the next.
const NEXT: f32 = 0.06;
/// Seconds in which a square fills.
const FILLING: f32 = 0.12;
const FULL: f32 = CELLS as f32 * NEXT + FILLING;
const FADING: f32 = 0.32;
const ROUND: f32 = FULL + FADING;

/// Nine squares that fill one by one, fade together and fill again in another
/// order. Shows that work goes on.
pub fn loader(ui: &mut Ui, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let time = is_enabled(ui.ctx()).then(|| ui.input(|i| i.time));
    if time.is_some() {
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
    let gap = (size / 10.0).round().max(1.0);
    let side = (size - 2.0 * gap) / 3.0;
    for (i, strength) in squares(time).into_iter().enumerate() {
        let corner = vec2((i % 3) as f32, (i / 3) as f32) * (side + gap);
        let square = Rect::from_min_size(rect.min + corner, Vec2::splat(side));
        ui.painter().rect_filled(square, 1, theme::OFF);
        let grown = square.shrink(side * 0.3 * (1.0 - strength));
        let color = theme::PORTAL.gamma_multiply(strength);
        ui.painter().rect_filled(grown, 1, color);
    }
    response
}

/// How full each square is; without a time, a still picture.
fn squares(time: Option<f64>) -> [f32; CELLS] {
    let Some(time) = time else {
        return [1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    };
    let round = (time / f64::from(ROUND)).floor();
    let age = (time - round * f64::from(ROUND)) as f32;
    let left = 1.0 - ((age - FULL) / FADING).clamp(0.0, 1.0);
    let mut strengths = [0.0; CELLS];
    for (turn, square) in order(round as u64).into_iter().enumerate() {
        let filled = ((age - turn as f32 * NEXT) / FILLING).clamp(0.0, 1.0);
        strengths[square] = filled * left;
    }
    strengths
}

/// The squares in the order of a round, shuffled anew each time.
fn order(round: u64) -> [usize; CELLS] {
    let mut order = std::array::from_fn(|i| i);
    // SplitMix64.
    let mut state = round.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    for last in (1..CELLS).rev() {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        order.swap(last, (scramble(state) % (last as u64 + 1)) as usize);
    }
    order
}

/// Turns numbers that follow each other into ones that look random.
pub fn scramble(mut bits: u64) -> u64 {
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    bits ^ (bits >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_fill_one_by_one_and_fade_together() {
        let at = |age: f32| squares(Some(f64::from(age)));
        let full = |s: [f32; CELLS]| s.iter().filter(|&&v| v > 0.99).count();
        assert_eq!(full(at(0.0)), 0);
        assert_eq!(full(at(FILLING + 3.0 * NEXT + 0.01)), 4);
        assert_eq!(full(at(FULL - 0.001)), CELLS);
        let fading = at(FULL + FADING / 2.0);
        assert!(fading.iter().all(|&v| (v - 0.5).abs() < 0.05));
    }

    #[test]
    fn every_round_uses_all_squares_in_a_new_order() {
        for round in 0..200 {
            let mut sorted = order(round);
            assert_ne!(sorted, order(round + 1));
            sorted.sort_unstable();
            assert_eq!(sorted, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        }
    }
}
