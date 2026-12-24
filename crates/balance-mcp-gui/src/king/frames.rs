//! The drawings, made by hand in `frames.txt`. Every one looks to the right and
//! stands on its last row.

use std::sync::LazyLock;

/// Rows of the highest drawing.
pub const HEIGHT: usize = 63;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Animation {
    Idle,
    Ready,
    WalkOut,
    WalkBack,
    Turn,
    Wipe,
    Proud,
    Weary,
    PortalOpen,
    PortalLoop,
    PortalClose,
    PortalRift,
}

impl Animation {
    pub const ALL: [(Self, &str); 12] = [
        (Self::Idle, "idle"),
        (Self::Ready, "ready"),
        (Self::WalkOut, "walk_out"),
        (Self::WalkBack, "walk_back"),
        (Self::Turn, "turn"),
        (Self::Wipe, "wipe"),
        (Self::Proud, "proud"),
        (Self::Weary, "weary"),
        (Self::PortalOpen, "portal_open"),
        (Self::PortalLoop, "portal_loop"),
        (Self::PortalClose, "portal_close"),
        (Self::PortalRift, "portal_rift"),
    ];
}

/// Rows from top to bottom, all ASCII, blanks at the end left out.
pub type Frame = Vec<&'static str>;

/// All frames of an animation, equally high.
pub fn frames(animation: Animation) -> &'static [Frame] {
    static ALL: LazyLock<[Vec<Frame>; 12]> =
        LazyLock::new(|| Animation::ALL.map(|(_, name)| read(name)));
    &ALL[animation as usize]
}

/// Each frame follows a line such as `--- idle 01 ---`.
fn read(name: &str) -> Vec<Frame> {
    let mut frames: Vec<Frame> = Vec::new();
    let mut wanted = false;
    for line in include_str!("frames.txt").lines() {
        let title = line
            .strip_prefix("--- ")
            .and_then(|l| l.strip_suffix(" ---"));
        if let Some((animation, _)) = title.and_then(|t| t.rsplit_once(' ')) {
            wanted = animation == name;
            if wanted {
                frames.push(Vec::new());
            }
        } else if let Some(frame) = frames.last_mut().filter(|_| wanted) {
            frame.push(line);
        }
    }
    let used = |frame: &Frame| frame.iter().rposition(|row| !row.is_empty());
    let height = frames
        .iter()
        .filter_map(used)
        .max()
        .map_or(0, |last| last + 1);
    for frame in &mut frames {
        frame.resize(height, "");
    }
    frames
}

/// The frame of an endless animation at a time.
pub fn looped(animation: Animation, time: f32, length: f32) -> &'static Frame {
    let frames = frames(animation);
    let part = (time / length).rem_euclid(1.0);
    &frames[((part * frames.len() as f32) as usize).min(frames.len() - 1)]
}

/// The frame of an animation that ends on its last one.
pub fn once(animation: Animation, time: f32, length: f32) -> &'static Frame {
    let frames = frames(animation);
    let part = (time / length).max(0.0);
    &frames[((part * frames.len() as f32) as usize).min(frames.len() - 1)]
}

/// The character that looks the same in a mirror.
pub fn mirrored(glyph: u8) -> u8 {
    const PAIRS: [(u8, u8); 6] = [
        (b'(', b')'),
        (b'[', b']'),
        (b'{', b'}'),
        (b'<', b'>'),
        (b'/', b'\\'),
        (b'`', b'\''),
    ];
    for (a, b) in PAIRS {
        if glyph == a {
            return b;
        } else if glyph == b {
            return a;
        }
    }
    glyph
}
