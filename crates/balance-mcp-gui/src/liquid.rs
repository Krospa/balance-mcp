//! Colours that flow into each other behind the king, like paint stirred into
//! water. They run faster during a test, and the verdict tints them. A model that
//! is dropped on them splashes, and other colours spread from there.

use balance_mcp_core::Verdict;
use eframe::egui::{Color32, Mesh, Pos2, Rect, Rgba, lerp, pos2, remap_clamp};

/// Distance between the points whose colour is worked out, in window points.
const GRID: f32 = 8.0;
/// Size of the largest swirls, in window points.
const SWIRL: f32 = 330.0;
const CALM: f32 = 0.16;
const STIRRED: f32 = 0.8;
/// Seconds until about two thirds of a change have happened.
const EASING: f32 = 0.9;

/// Speed right after a splash.
const SPLASHED: f32 = 2.6;
/// Seconds until new colours have reached every corner.
const SPREADING: f32 = 1.8;
/// Width of the edge where old and new colours mix, in window points.
const EDGE: f32 = 150.0;
/// How far the edge runs ahead or stays behind along the swirls.
const WAVES: f32 = 130.0;

/// Colours that are stirred together: the ground, and two on top of it.
type Palette = [Color32; 3];

/// All dark enough for pale words on top of them. Plain green, red and yellow are
/// left to the verdict.
const PALETTES: [Palette; 5] = [
    // Sea.
    [rgb(9, 42, 44), rgb(20, 88, 80), rgb(18, 50, 88)],
    // Copper and petrol.
    [rgb(38, 28, 24), rgb(118, 66, 34), rgb(16, 74, 86)],
    // Ink and steel.
    [rgb(14, 24, 42), rgb(52, 84, 118), rgb(12, 66, 78)],
    // Moss and bark.
    [rgb(26, 32, 20), rgb(78, 88, 36), rgb(74, 50, 32)],
    // Sand and graphite.
    [rgb(32, 34, 36), rgb(104, 88, 66), rgb(40, 66, 74)],
];

const fn rgb(red: u8, green: u8, blue: u8) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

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

/// New colours on their way over the old ones.
#[derive(Debug, Clone, Copy)]
struct Splash {
    palette: usize,
    /// Where it started, or the middle if nobody knows.
    from: Option<Pos2>,
    age: f32,
}

#[derive(Debug)]
pub struct Liquid {
    palette: usize,
    /// From the oldest to the newest.
    splashes: Vec<Splash>,
    /// How far it has flowed.
    flowed: f32,
    speed: f32,
    tint: Rgba,
    last: Option<f64>,
}

impl Liquid {
    /// Any number stands for some colours; see `colours`.
    pub fn new(colours: usize) -> Self {
        Self {
            palette: colours % PALETTES.len(),
            splashes: Vec::new(),
            // A moment at which the colours are well spread.
            flowed: 7.0,
            speed: CALM,
            tint: Mood::Testing.tint().into(),
            last: None,
        }
    }

    /// The number of the colours that are here or on their way.
    pub fn colours(&self) -> usize {
        self.splashes.last().map_or(self.palette, |s| s.palette)
    }

    /// Something fell into the paint: the next colours spread from there.
    pub fn splash(&mut self, from: Option<Pos2>) {
        let palette = (self.colours() + 1) % PALETTES.len();
        self.splashes.push(Splash {
            palette,
            from,
            age: 0.0,
        });
        self.speed = SPLASHED;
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
        for splash in &mut self.splashes {
            splash.age += passed;
        }
        while self.splashes.first().is_some_and(|s| s.age >= SPREADING) {
            self.palette = self.splashes.remove(0).palette;
        }
    }

    /// Takes on the colours of a mood at once, without any movement.
    pub fn stand(&mut self, mood: Mood) {
        self.tint = mood.tint().into();
        self.last = None;
        self.palette = self.colours();
        self.splashes.clear();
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
                let swirl = self.swirl(from_corner.x, from_corner.y);
                let mut ground = Rgba::from(PALETTES[self.palette][0]);
                let mut color = self.color(swirl, self.palette);
                for splash in &self.splashes {
                    let part = splash.part(at, rect, swirl);
                    ground = mix(ground, PALETTES[splash.palette][0].into(), part);
                    color = mix(color, self.color(swirl, splash.palette), part);
                }
                // Deeper towards the king, whose cape is thin.
                let depth = remap_clamp(at.x, rect.center().x..=rect.right(), 0.0..=0.5);
                mesh.colored_vertex(at, mix(color, ground, depth).into());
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

    /// How much of each colour of a palette, and of the tint, is at a place.
    fn swirl(&self, x: f32, y: f32) -> [f32; 3] {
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
        let first = remap_clamp(wave(u * 1.2 + v * 0.4), 0.2..=1.0, 0.0..=1.0);
        let second = remap_clamp(wave(v * 1.4 - u * 0.5 + 2.0), 0.35..=1.0, 0.0..=1.0);
        let tint = remap_clamp(wave(u * 0.8 - v * 1.1 + 4.2), 0.45..=1.0, 0.0..=1.0);
        [first, second, tint]
    }

    fn color(&self, [first, second, tint]: [f32; 3], palette: usize) -> Rgba {
        let [ground, one, other] = PALETTES[palette].map(Rgba::from);
        let color = mix(mix(ground, one, first), other, second * 0.8);
        mix(color, self.tint, tint * 0.8)
    }
}

impl Splash {
    /// How much of the new colours has arrived at a place, from 0 to 1.
    fn part(&self, at: Pos2, area: Rect, swirl: [f32; 3]) -> f32 {
        let from = self.from.unwrap_or(area.center());
        let progress = (self.age / SPREADING).clamp(0.0, 1.0);
        // Fast at first, like a drop that hits the water.
        let progress = 1.0 - (1.0 - progress).powi(2);
        let corners = [area.min, area.right_top(), area.left_bottom(), area.max];
        let farthest = corners.map(|c| c.distance(from)).into_iter();
        let farthest = farthest.fold(0.0, f32::max) + EDGE + WAVES;
        let edge = progress * farthest + WAVES * (swirl[0] - swirl[1]).min(0.0);
        let part = ((edge - at.distance(from)) / EDGE).clamp(0.0, 1.0);
        part * part * (3.0 - 2.0 * part)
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
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1300.0, 400.0));
        for (colours, mood) in (0..PALETTES.len()).flat_map(|c| MOODS.map(|m| (c, m))) {
            let mut liquid = Liquid::new(colours);
            liquid.stand(mood);
            for second in 0..40 {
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
            let mut liquid = Liquid::new(0);
            for frame in 0..100 {
                liquid.flow(f64::from(frame) / 30.0, mood);
            }
            liquid.flowed
        };
        assert!(distance(Mood::Testing) > distance(Mood::Verdict(None)) + 1.0);
        let mut liquid = Liquid::new(0);
        liquid.flow(0.0, Mood::Testing);
        let before = liquid.flowed;
        liquid.flow(3600.0, Mood::Testing);
        assert!(liquid.flowed - before < 0.5);
    }

    /// The colours in a corner, in the middle and in the opposite corner.
    fn looks(liquid: &Liquid) -> [Color32; 3] {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 330.0));
        let vertices = liquid.mesh(area).vertices;
        [0, vertices.len() / 2, vertices.len() - 1].map(|i| vertices[i].color)
    }

    #[test]
    fn a_splash_spreads_other_colours_from_where_it_fell() {
        let mood = Mood::Testing;
        let mut liquid = Liquid::new(0);
        liquid.flow(0.0, mood);
        liquid.splash(Some(pos2(0.0, 0.0)));
        let without = |liquid: &Liquid| {
            let mut plain = Liquid::new(0);
            (plain.flowed, plain.tint) = (liquid.flowed, liquid.tint);
            looks(&plain)
        };
        for frame in 1..=15 {
            liquid.flow(f64::from(frame) / 60.0, mood);
        }
        let (now, plain) = (looks(&liquid), without(&liquid));
        assert_ne!(now[0], plain[0]);
        assert_eq!(now[2], plain[2]);
        for frame in 16..=120 {
            liquid.flow(f64::from(frame) / 60.0, mood);
        }
        assert!(liquid.splashes.is_empty());
        assert_eq!(liquid.palette, 1);
        assert_ne!(looks(&liquid)[2], without(&liquid)[2]);
    }

    #[test]
    fn the_end_of_a_splash_is_not_a_jump() {
        let mut liquid = Liquid::new(0);
        liquid.splash(None);
        liquid.splashes[0].age = SPREADING;
        let before = looks(&liquid);
        liquid.stand(Mood::Testing);
        assert_eq!(before, looks(&liquid));
    }

    #[test]
    fn every_splash_brings_new_colours_even_in_quick_succession() {
        let mut liquid = Liquid::new(0);
        let seen: Vec<usize> = (0..PALETTES.len())
            .map(|_| {
                liquid.splash(None);
                liquid.colours()
            })
            .collect();
        assert_eq!(seen, [1, 2, 3, 4, 0]);
        // Saved by another version with more colours.
        assert!(Liquid::new(99).colours() < PALETTES.len());
    }
}
