//! Runs the real binary.

#![allow(clippy::unwrap_used)]

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_balance-mcp"))
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn exit_codes_follow_the_verdict() {
    for (args, code) in [
        (vec!["run", "models/gacha.json"], 0),
        (vec!["run", "models/survivor.json"], 1),
        (vec!["run", "models/duel.json", "--runs", "30"], 3),
        (vec!["run", "models/missing.json"], 2),
        (vec!["run", "models/gacha.json", "--runs", "0"], 2),
        (vec!["run", "models/gacha.json", "--policy", "nope"], 2),
        (vec!["run"], 2),
        (vec!["validate", "models/duel.json"], 0),
        (vec!["validate", "Cargo.toml"], 2),
    ] {
        let output = run(&args);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(code), "{args:?}: {stderr}");
    }
}

#[test]
fn json_goes_to_stdout_alone() {
    let output = run(&[
        "run",
        "models/duel.json",
        "--json",
        "--seed",
        "18446744073709551615",
    ]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["seed"], u64::MAX);
    assert_eq!(report["verdict"], "PASS");
    assert!(!output.stderr.is_empty());
}
