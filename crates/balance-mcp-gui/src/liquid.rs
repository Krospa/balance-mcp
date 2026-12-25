//! Colours that flow into each other behind the king, like paint stirred into
//! water. They run faster during a test, and the verdict tints them.

use balance_mcp_core::Verdict;
use eframe::egui::{Color32, Mesh, Rect, Rgba, lerp, pos2, remap_clamp};

/// Distance between the points whose colour is worked out, in window points.
const GRID: f32 = 8.0;
/// Size of the largest swirls, in window points.
const SWIRL: f32 = 330.0;
const CALM: f32 = 0.16;
const STIRRED: f32 = 0.8;
/// Seconds until about two thirds of a change have happened.
const EASING: f32 = 0.9;

// All dark enough for pale words on top of them.
const DEEP: Color32 = Color32::from_rgb(9, 42, 44);
const TEAL: Color32 = Color32::from_rgb(20, 88, 80);
const BLUE: Color32 = Color32::from_rgb(18, 50, 88);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Testing,
    Verdict(Option<Verdict>),
}

impl Mood {
    fn tint(self) -> Color32 {
        match self {
            Self::Testing => Color32::from_rgb(24, 116, 106),
            Self::Verdict(Some(Verdict::Pass)) => Color32::from_rgb(40, 102, 50),
            Self::Verdict(Some(Verdict::Fail)) => Color32::from_rgb(104, 48, 44),
            Self::Verdict(Some(Verdict::Inconclusive)) => Color32::from_rgb(98, 76, 30),
            Self::Verdict(None) => Color32::from_rgb(34, 84, 98),
        }
    }
}

#[derive(Debug)]
pub struct Liquid {
    /// How far it has flowed.
    flowed: f32,
    speed: f32,
    tint: Rgba,
    last: Option<f64>,
}

impl Liquid {
    pub fn new() -> Self {
        Self {
            // A moment at which the colours are well spread.
            flowed: 7.0,
            speed: CALM,
            tint: Mood::Testing.tint().into(),
            last: None,
        }
    }

    /// Flows on until `now`, in seconds.
    pub fn flow(&mut self, now: f64, mood: Mood) {
        // After a pause it goes on where it was.
        let passed = self.last.map_or(0.0, |last| (now - last).clamp(0.0, 0.3)) as f32;
        self.last = Some(now);
        let part = 1.0 - (-passed / EASING).exp();
        let speed = if mood == Mood::Testing { STIRRED } else { CALM };
        self.speed = lerp(self.speed..=speed, part);
        self.tint = mix(self.tint, mood.tint().into(), part);
        self.flowed += self.speed * passed;
    }

    /// Takes on the colours of a mood at once, without any movement.
    pub fn stand(&mut self, mood: Mood) {
        self.tint = mood.tint().into();
        self.last = None;
    }

    pub fn mesh(&self, rect: Rect) -> Mesh {
        let columns = (rect.width() / GRID).ceil().max(1.0) as u32;
        let rows = (rect.height() / GRID).ceil().max(1.0) as u32;
        let mut mesh = Mesh::default();
        for row in 0..=rows {
            for column in 0..=columns {
                let at = pos2(
                    lerp(rect.x_range(), column as f32 / columns as f32),
                    lerp(rect.y_range(), row as f32 / rows as f32),
                );
                let from_corner = (at - rect.min) / SWIRL;
                let color = self.color(from_corner.x, from_corner.y);
                // Deeper towards the king, whose cape is thin.
                let depth = remap_clamp(at.x, rect.center().x..=rect.right(), 0.0..=0.5);
                mesh.colored_vertex(at, mix(color, DEEP.into(), depth).into());
            }
        }
        for row in 0..rows {
            for column in 0..columns {
                let a = row * (columns + 1) + column;
                let below = a + columns + 1;
                mesh.add_triangle(a, a + 1, below);
                mesh.add_triangle(a + 1, below, below + 1);
            }
        }
        mesh
    }

    fn color(&self, x: f32, y: f32) -> Rgba {
        let time = self.flowed;
        // Every round bends the plane along the folds of the one before.
        let (mut u, mut v) = (x * 1.6, y * 2.1);
        for round in 1..=3 {
            let round = round as f32;
            let bend = 0.8 / round;
            u += bend * (round * 1.3 * v + time * 0.7 + round * 1.9).sin();
            v += bend * (round * 1.5 * u - time * 0.5 + round * 4.1).cos();
        }
        let wave = |value: f32| 0.5 + 0.5 * value.sin();
        let teal = remap_clamp(wave(u * 1.2 + v * 0.4), 0.2..=1.0, 0.0..=1.0);
        let blue = remap_clamp(wave(v * 1.4 - u * 0.5 + 2.0), 0.35..=1.0, 0.0..=1.0);
        let tint = remap_clamp(wave(u * 0.8 - v * 1.1 + 4.2), 0.45..=1.0, 0.0..=1.0);
        let mut color = Rgba::from(DEEP);
        color = mix(color, TEAL.into(), teal);
        color = mix(color, BLUE.into(), blue * 0.8);
        mix(color, self.tint, tint * 0.8)
    }
}

fn mix(from: Rgba, to: Rgba, part: f32) -> Rgba {
    from * (1.0 - part) + to * part
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;
    use eframe::egui::vec2;

    const MOODS: [Mood; 5] = [
        Mood::Testing,
        Mood::Verdict(None),
        Mood::Verdict(Some(Verdict::Pass)),
        Mood::Verdict(Some(Verdict::Fail)),
        Mood::Verdict(Some(Verdict::Inconclusive)),
    ];

    fn luminance(color: Color32) -> f32 {
        let color = Rgba::from(color);
        0.2126 * color.r() + 0.7152 * color.g() + 0.0722 * color.b()
    }

    #[test]
    fn words_stay_readable_wherever_the_colours_flow() {
        let words = luminance(theme::BONE);
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1900.0, 400.0));
        for mood in MOODS {
            let mut liquid = Liquid::new();
            liquid.stand(mood);
            for second in 0..200 {
                liquid.flow(f64::from(second) * 0.3, mood);
                for vertex in liquid.mesh(area).vertices.iter().step_by(37) {
                    let contrast = (words + 0.05) / (luminance(vertex.color) + 0.05);
                    assert!(contrast > 4.5, "{contrast} on {:?}", vertex.color);
                }
            }
        }
    }

    #[test]
    fn it_runs_faster_during_a_test_and_does_not_jump_after_a_pause() {
        let distance = |mood| {
            let mut liquid = Liquid::new();
            for frame in 0..100 {
                liquid.flow(f64::from(frame) / 30.0, mood);
            }
            liquid.flowed
        };
        assert!(distance(Mood::Testing) > distance(Mood::Verdict(None)) + 1.0);
        let mut liquid = Liquid::new();
        liquid.flow(0.0, Mood::Testing);
        let before = liquid.flowed;
        liquid.flow(3600.0, Mood::Testing);
        assert!(liquid.flowed - before < 0.5);
    }
}
