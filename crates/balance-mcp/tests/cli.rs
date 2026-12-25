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

#[test]
fn every_template_is_a_working_model() {
    let folder = tempfile::tempdir().unwrap();
    for template in ["survivor", "gacha", "duel", "idle", "roguelite"] {
        let path = folder.path().join(format!("{template}.json"));
        let path = path.to_str().unwrap();
        let init = ["init", path, "--template", template];
        assert_eq!(run(&init).status.code(), Some(0));
        assert_eq!(run(&["validate", path]).status.code(), Some(0));
        // A second init must not overwrite the designer's work.
        let again = run(&init);
        assert_eq!(again.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&again.stderr).contains("already exists"));
    }
}

#[test]
fn analysis_commands_print_text_and_json() {
    let commands: [&[&str]; 6] = [
        &["items", "models/survivor.json"],
        &["policies", "models/survivor.json"],
        &["policies", "models/roguelite.json"],
        &["sensitivity", "models/survivor.json", "--only", "/params"],
        &["suggest", "models/duel.json"],
        &["diff", "models/duel.json", "models/duel.json"],
    ];
    for command in commands {
        let mut args = command.to_vec();
        // The duel needs more runs than this to decide, so `diff` exits with 3.
        args.extend([
            "--runs",
            if command[0] == "suggest" {
                "5000"
            } else {
                "100"
            },
        ]);
        let expected = if command[0] == "diff" { 3 } else { 0 };
        let text = run(&args);
        let stderr = String::from_utf8_lossy(&text.stderr);
        assert_eq!(text.status.code(), Some(expected), "{args:?}: {stderr}");
        assert!(!text.stdout.is_empty());
        args.push("--json");
        let json = run(&args).stdout;
        assert!(
            serde_json::from_slice::<serde_json::Value>(&json).is_ok(),
            "{args:?}"
        );
    }
}

#[test]
fn a_closed_shop_is_a_warning_and_not_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("closed.json");
    std::fs::write(&path, CLOSED_SHOP).unwrap();
    let output = run(&["validate", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Model is valid"), "{text}");
    assert!(text.contains("Warning at /shop: no rule opens"), "{text}");
    let output = run(&["validate", "models/roguelite.json"]);
    assert!(!String::from_utf8_lossy(&output.stdout).contains("Warning"));
}

const CLOSED_SHOP: &str = r#"{
    "schema_version": 1,
    "clock": { "step": 1, "max_steps": 1, "timeout_outcome": "end" },
    "state": { "gold": 5 },
    "shop": { "blade": { "currency": "gold", "costs": [1] } },
    "rules": []
}"#;
