use super::*;

/// Plays the scene at 50 frames per second and returns the acts in order.
fn play(king: &mut King, from: f64, seconds: f64) -> Vec<Act> {
    let mut acts = vec![king.act];
    for frame in 0..=(seconds * 50.0) as usize {
        king.scene(from + frame as f64 / 50.0);
        if acts.last() != Some(&king.act) {
            acts.push(king.act);
        }
    }
    acts
}

fn count(scene: &Scene, inks: &[Ink]) -> usize {
    let glyphs = scene.glyphs.iter().flatten();
    glyphs.filter(|g| inks.contains(&g.ink)).count()
}

const FIGURE: [Ink; 3] = [Ink::Blade, Ink::Body, Ink::Cape];

#[test]
fn a_task_is_a_round_trip() {
    let mut king = King::new();
    play(&mut king, 0.0, 1.0);
    assert!(!king.is_busy());
    king.depart(1.0);
    // The result is ready long before the king is through the portal.
    king.arrive(Mood::Proud);
    let acts = play(&mut king, 1.0, 14.0);
    let trip = [
        Act::Leave,
        Act::Away,
        Act::Return,
        Act::Wipe,
        Act::React(Mood::Proud),
        Act::Idle,
    ];
    assert_eq!(acts, trip);
}

#[test]
fn the_king_stays_away_while_the_work_lasts() {
    let mut king = King::new();
    king.depart(0.0);
    assert_eq!(play(&mut king, 0.0, 30.0), [Act::Leave, Act::Away]);
    let empty = king.scene(30.0);
    assert_eq!(count(&empty, &FIGURE), 0);
    assert!(count(&empty, &[Ink::Rim]) > 0);
    king.arrive(Mood::Neutral);
    let acts = play(&mut king, 30.0, 9.0);
    assert_eq!(acts, [Act::Away, Act::Return, Act::Wipe, Act::Idle]);
}

#[test]
fn a_new_task_on_the_way_home_is_not_lost() {
    let mut king = King::new();
    king.depart(0.0);
    king.arrive(Mood::Neutral);
    play(&mut king, 0.0, 3.0);
    assert_eq!(king.act, Act::Return);
    king.depart(3.1);
    let acts = play(&mut king, 3.1, 6.0);
    assert_eq!(acts, [Act::Return, Act::Leave, Act::Away]);
}

#[test]
fn every_drawing_is_there_and_fits_the_scene() {
    for (animation, name) in Animation::ALL {
        let frames = frames(animation);
        assert!(frames.len() >= 3, "{name} has {} frames", frames.len());
        for frame in frames {
            assert!(frame.len() <= HEIGHT, "{name} is too high");
            assert!(frame.iter().any(|row| !row.is_empty()), "{name} is empty");
            assert!(frame.iter().all(|row| row.is_ascii()), "{name}");
            assert!(
                frame.iter().all(|row| row.len() <= RIGHT as usize),
                "{name}"
            );
        }
    }
}

#[test]
fn the_king_is_complete_at_home_and_gone_beyond_the_portal() {
    let mut king = King::new();
    assert!(count(&king.scene(0.0), &FIGURE) > 600);
    king.depart(0.0);
    let last = (READY + WALK - 0.01) as f64;
    assert!(count(&king.scene(last), &FIGURE) < 20);
    king.arrive(Mood::Neutral);
    let gone = (READY + WALK + CLOSING + 0.01) as f64;
    king.scene(gone);
    // On the way back the king comes out of the open portal bit by bit.
    let start = gone + (SHORTEST_ABSENCE + 0.01) as f64;
    assert_eq!(count(&king.scene(start), &FIGURE), 0);
    assert_eq!(king.act, Act::Return);
    let home = start + (OPENING + WALK - 0.01) as f64;
    assert!(count(&king.scene(home), &FIGURE) > 600);
}

#[test]
fn a_mirror_swaps_pairs() {
    for letter in b' '..=b'~' {
        assert_eq!(mirrored(mirrored(letter)), letter);
    }
    assert_eq!(mirrored(b'/'), b'\\');
}
