//! The king who carries out the tests: waits with a great sword on the shoulder,
//! leaves through a portal when work starts and comes back with the result.
//!
//! Nothing here waits for the king. Results are shown as soon as they exist.

mod frames;
#[cfg(test)]
mod tests;

pub use frames::HEIGHT;
use frames::{Animation, Frame, frames, looped, mirrored, once};

/// The columns of the scene. A drawing of the waiting king starts at column 0.
const LEFT: i32 = -3;
const RIGHT: i32 = PORTAL + 31;
pub const WIDTH: usize = (RIGHT - LEFT) as usize;
/// The middle of the portal.
const PORTAL: i32 = 80;

// Durations in seconds.
const READY: f32 = 0.4;
const OPENING: f32 = 0.4;
const CLOSING: f32 = 0.35;
const SHORTEST_ABSENCE: f32 = 0.35;
const TURN: f32 = 0.3;
const WIPE: f32 = 1.7;
const REACTION: f32 = 1.6;
const BREATH: f32 = 3.7;
const SWIRL: f32 = 0.9;
const FLICKER: f32 = 0.7;

/// One frame of walking.
const STEP: f32 = 0.85 / 16.0;
/// Columns that a step covers. Whole ones keep a foot on the ground from sliding.
const STEP_COLUMNS: i32 = 3;
/// Steps until cape and sword have vanished too.
const STEPS: i32 = 27;
const WALK: f32 = STEPS as f32 * STEP;
/// Steps left on the way home when the portal is free to close.
const CLEAR: i32 = 11;
/// The frame of the way home that is closest to standing.
const LAST_STEP: i32 = 10;

/// What a character stands for, which decides its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Blade,
    Body,
    Cape,
    Rim,
    Swirl,
    /// Digits inside the portal.
    Digit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    pub letter: char,
    pub ink: Ink,
}

/// A page of characters.
#[derive(Debug)]
pub struct Scene {
    glyphs: Vec<Option<Glyph>>,
}

/// Where a drawing goes.
#[derive(Debug, Clone, Copy)]
struct Place {
    /// The column of its first character.
    column: i32,
    /// Goes to the left from there.
    mirrored: bool,
    /// What lies further to the right is beyond the portal.
    end: i32,
}

impl Place {
    fn at(column: i32) -> Self {
        Self {
            column,
            mirrored: false,
            end: RIGHT,
        }
    }
}

impl Scene {
    fn new() -> Self {
        Self {
            glyphs: vec![None; WIDTH * HEIGHT],
        }
    }

    pub fn rows(&self) -> impl Iterator<Item = &[Option<Glyph>]> {
        self.glyphs.chunks(WIDTH)
    }

    fn draw(&mut self, frame: &Frame, place: Place, rise: usize, ink: fn(u8) -> Ink) {
        let top = HEIGHT.saturating_sub(frame.len() + rise);
        for (row, line) in frame.iter().enumerate() {
            let line = line.as_bytes();
            for (i, &letter) in line.iter().enumerate() {
                let offset = i as i32;
                let (column, letter) = if place.mirrored {
                    (place.column - offset, mirrored(letter))
                } else {
                    (place.column + offset, letter)
                };
                if column < LEFT || column >= place.end || (letter == b' ' && !is_gap(line, i)) {
                    continue;
                }
                let at = (top + row) * WIDTH + (column - LEFT) as usize;
                if let Some(glyph) = self.glyphs.get_mut(at) {
                    *glyph = (letter != b' ').then(|| Glyph {
                        letter: letter.into(),
                        ink: ink(letter),
                    });
                }
            }
        }
    }
}

/// Whether a blank is a small gap in a figure, which hides what is behind it.
fn is_gap(line: &[u8], at: usize) -> bool {
    let filled = |range: Option<&[u8]>| range.is_some_and(|r| r.iter().any(|&c| c != b' '));
    filled(line.get(at.saturating_sub(2)..at)) && filled(line.get(at..line.len().min(at + 3)))
}

fn figure_ink(letter: u8) -> Ink {
    match letter {
        b'@' | b'O' | b'T' => Ink::Blade,
        b':' | b'.' | b'`' | b'\'' | b',' | b';' | b'!' => Ink::Cape,
        _ => Ink::Body,
    }
}

fn portal_ink(letter: u8) -> Ink {
    match letter {
        b'@' | b'#' | b'%' | b'|' | b'/' | b'\\' => Ink::Rim,
        b'0' | b'1' => Ink::Digit,
        _ => Ink::Swirl,
    }
}

/// How the news is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Neutral,
    Proud,
    Weary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Idle,
    Leave,
    Away,
    Return,
    Wipe,
    React(Mood),
}

/// Times are in seconds from any fixed moment.
#[derive(Debug)]
pub struct King {
    act: Act,
    since: f64,
    /// Set once there is a result to bring back.
    news: Option<Mood>,
    /// Another task came in on the way home.
    again: bool,
}

impl King {
    pub fn new() -> Self {
        Self {
            act: Act::Idle,
            since: 0.0,
            news: None,
            again: false,
        }
    }

    /// A task has started.
    pub fn depart(&mut self, now: f64) {
        match self.act {
            Act::Leave | Act::Away => self.news = None,
            Act::Return => self.again = true,
            Act::Idle | Act::Wipe | Act::React(_) => {
                self.news = None;
                self.begin(Act::Leave, now);
            }
        }
    }

    /// The task is finished.
    pub fn arrive(&mut self, mood: Mood) {
        // A second result on the way home replaces the first; no need to go back.
        self.again = false;
        if self.act != Act::Idle {
            self.news = Some(mood);
        }
    }

    /// Whether the scene changes quickly and needs a high frame rate.
    pub fn is_busy(&self) -> bool {
        self.act != Act::Idle
    }

    /// Whether the king is on the way out or beyond the portal.
    pub fn is_leaving(&self) -> bool {
        matches!(self.act, Act::Leave | Act::Away)
    }

    /// Whether the king is anywhere but at home.
    pub fn is_travelling(&self) -> bool {
        self.is_leaving() || self.act == Act::Return
    }

    fn begin(&mut self, act: Act, now: f64) {
        self.act = act;
        self.since = now;
    }

    /// Moves on to the next act when its time has come.
    fn advance(&mut self, now: f64) {
        let age = (now - self.since) as f32;
        match self.act {
            Act::Leave if age > READY + WALK + CLOSING => self.begin(Act::Away, now),
            Act::Away if age > SHORTEST_ABSENCE && self.news.is_some() => {
                self.begin(Act::Return, now);
            }
            Act::Return if age > OPENING + WALK + TURN => {
                if self.again {
                    self.again = false;
                    self.news = None;
                    self.begin(Act::Leave, now);
                } else {
                    self.begin(Act::Wipe, now);
                }
            }
            Act::Wipe if age > WIPE => {
                let next = match self.news.take() {
                    None | Some(Mood::Neutral) => Act::Idle,
                    Some(mood) => Act::React(mood),
                };
                self.begin(next, now);
            }
            Act::React(_) if age > REACTION => self.begin(Act::Idle, now),
            _ => {}
        }
    }

    /// The scene at a moment.
    pub fn scene(&mut self, now: f64) -> Scene {
        self.advance(now);
        let age = (now - self.since) as f32;
        let mut scene = Scene::new();
        // Every drawing of the portal starts at its own leftmost spark.
        if let Some((frame, middle, rise)) = self.portal(age) {
            scene.draw(frame, Place::at(PORTAL - middle), rise, portal_ink);
        }
        if let Some((frame, place)) = self.figure(age) {
            scene.draw(frame, place, 0, figure_ink);
        }
        scene
    }

    /// The portal with its middle column and its height above the ground.
    fn portal(&self, age: f32) -> Option<(&'static Frame, i32, usize)> {
        let closing = match self.act {
            Act::Leave => age - READY - WALK,
            Act::Return => age - OPENING - (STEPS - CLEAR) as f32 * STEP,
            // A thin rift flickers while the work goes on.
            Act::Away => return Some((looped(Animation::PortalRift, age, FLICKER), 4, 5)),
            _ => return None,
        };
        if age < OPENING {
            Some((once(Animation::PortalOpen, age, OPENING), 27, 0))
        } else if closing < 0.0 {
            Some((looped(Animation::PortalLoop, age - OPENING, SWIRL), 24, 0))
        } else if closing < CLOSING {
            Some((once(Animation::PortalClose, closing, CLOSING), 20, 0))
        } else {
            None
        }
    }

    fn figure(&self, age: f32) -> Option<(&'static Frame, Place)> {
        let home = Place::at(0);
        let once = |animation, time, length| Some((once(animation, time, length), home));
        match self.act {
            Act::Idle => Some((looped(Animation::Idle, age, BREATH), home)),
            Act::Leave if age < READY => once(Animation::Ready, age, READY),
            Act::Leave => {
                let step = ((age - READY) / STEP) as i32;
                let place = Place {
                    end: PORTAL,
                    ..Place::at(1 + step * STEP_COLUMNS)
                };
                Some((walking(Animation::WalkOut, step), place))
            }
            Act::Away => None,
            Act::Return if age < OPENING + WALK => {
                let left = STEPS - ((age - OPENING).max(0.0) / STEP) as i32;
                let place = Place {
                    column: 48 + left * STEP_COLUMNS,
                    mirrored: true,
                    end: PORTAL,
                };
                Some((walking(Animation::WalkBack, LAST_STEP - left), place))
            }
            // Starts with the back to the portal.
            Act::Return => once(Animation::Turn, age - OPENING - WALK, TURN),
            Act::Wipe => once(Animation::Wipe, age, WIPE),
            Act::React(Mood::Weary) => once(Animation::Weary, age, REACTION),
            Act::React(_) => once(Animation::Proud, age, REACTION),
        }
    }
}

fn walking(animation: Animation, step: i32) -> &'static Frame {
    let frames = frames(animation);
    &frames[step.rem_euclid(frames.len() as i32) as usize]
}
