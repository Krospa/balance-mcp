//! Checks the sample models against results worked out independently.

#![allow(clippy::unwrap_used)]

use balance_mcp_core::{Limits, Model, Report, Settings, simulate};

fn report(name: &str, runs: usize) -> Report {
    let path = format!("{}/../../models/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let model = Model::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let settings = Settings {
        runs,
        ..Settings::default()
    };
    let batch = simulate(&model, &settings, &Limits::default()).unwrap();
    Report::new(&model, &batch)
}

#[test]
fn gacha_matches_the_exact_mean() {
    let mut mean = 0.0;
    let mut reached = 1.0;
    for pull in 1..=90_u32 {
        let ramp = f64::from(pull.saturating_sub(73)) * 0.06;
        let rate = if pull == 90 {
            1.0
        } else {
            (0.006 + ramp).min(1.0)
        };
        mean += f64::from(pull) * reached * rate;
        reached *= 1.0 - rate;
    }
    let report = report("gacha", 50_000);
    let [low, high] = report.targets[0].ci95.unwrap();
    assert!(low < mean && mean < high, "{mean} not in [{low}, {high}]");
}

/// Chance that a fighter has dealt 100 damage after each round.
fn felled_by(attack: u32, crit: f64) -> Vec<f64> {
    // `standing[d]` is the chance of having dealt `d` damage, below 100.
    let mut standing = vec![0.0; 100];
    standing[0] = 1.0;
    let mut out = vec![0.0];
    for _ in 0..100 {
        let mut next = vec![0.0; 100];
        for (damage, chance) in standing.iter().enumerate() {
            for (hits, p) in [(1, 1.0 - crit), (2, crit)] {
                if let Some(cell) = next.get_mut(damage + (hits * attack) as usize) {
                    *cell += chance * p;
                }
            }
        }
        standing = next;
        out.push(1.0 - standing.iter().sum::<f64>());
    }
    out
}

#[test]
fn duel_matches_the_exact_win_rate() {
    let (knight, ogre) = (felled_by(12, 0.25), felled_by(15, 0.05));
    // The knight strikes first, so it wins if the ogre had not finished before.
    let exact: f64 = (1..=100)
        .map(|round| (knight[round] - knight[round - 1]) * (1.0 - ogre[round - 1]))
        .sum();
    let [low, high] = report("duel", 50_000).outcomes["knight_wins"].ci95;
    assert!(
        low < exact && exact < high,
        "{exact} not in [{low}, {high}]"
    );
}

/// Continuous integration runs this on Linux, Windows and macOS, so it also
/// proves that they agree. If a deliberate change alters results, update the
/// numbers and say so in the changelog.
#[test]
fn survivor_results_are_the_same_everywhere() {
    let report = report("survivor", 2_000);
    let json = serde_json::to_string(&report).unwrap();
    assert_eq!(json, include_str!("survivor_seed42_2000.json").trim_end());
    assert!(json.len() < 2_048, "{} bytes", json.len());
}
