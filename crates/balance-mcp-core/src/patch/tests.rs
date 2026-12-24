use super::*;

const TEXT: &str = r#"{
  "schema_version": 1,
  "clock": { "step": 1, "max_steps": 3, "timeout_outcome": "x" },
  "params": { "a": { "value": 1.50, "bounds": [0, 9] },   "b": { "value": 2, "locked": true }, "c": 3,
    "free": { "value": 1 } },
  "tables": { "w": [{ "from": 0, "hp": { "bounds": [1, 5], "value": 1 } }, { "from": 2, "hp": { "value": 2, "bounds": [1, 5] } }] },
  "stats": { "s": 0 },
  "state": { "x": 0 },
  "items": { "i": { "weight": { "value": 1, "bounds": [0, 2] }, "max_stacks": 1,
    "effects": [{ "stat": "s", "mode": "flat", "value": { "value": 1, "bounds": [0, 2] } }] } },
  "rules": [{ "id": "r", "do": [{ "op": "set", "target": "x", "value": 1 }] }]
}
"#;

fn changes(list: &[(&str, f64)]) -> Vec<Change> {
    let change = |(path, value): &(&str, f64)| Change {
        path: (*path).into(),
        value: *value,
    };
    list.iter().map(change).collect()
}

fn reasons(list: &[(&str, f64)]) -> Vec<String> {
    match patch(TEXT, &changes(list)) {
        Err(PatchError::Rejected(r)) => r.iter().map(ToString::to_string).collect(),
        other => panic!("expected a rejection, got {other:?}"),
    }
}

#[test]
fn only_the_numbers_change() {
    let list = [
        ("/tables/w/1/hp", 4.25),
        ("/params/a", 7.0),
        ("/items/i/effects/0/value", 0.5),
        ("/tables/w/0/hp", 3.0),
        ("/items/i/weight", 2.0),
    ];
    let patched = patch(TEXT, &changes(&list)).unwrap();
    let expected = TEXT
        .replace("1.50", "7")
        .replace(
            "\"bounds\": [1, 5], \"value\": 1",
            "\"bounds\": [1, 5], \"value\": 3",
        )
        .replace("\"value\": 2, \"bounds\"", "\"value\": 4.25, \"bounds\"")
        .replace(
            "\"flat\", \"value\": { \"value\": 1",
            "\"flat\", \"value\": { \"value\": 0.5",
        )
        .replace("\"weight\": { \"value\": 1", "\"weight\": { \"value\": 2");
    assert_eq!(patched.text, expected);
    assert_eq!(patched.changes[1].before, 1.5);
    assert_ne!(patched.before.hash(), patched.after.hash());
}

#[test]
fn a_byte_order_mark_is_kept() {
    let text = format!("\u{feff}{TEXT}");
    let patched = patch(&text, &changes(&[("/params/a", 2.0)])).unwrap();
    assert_eq!(patched.text, text.replace("1.50", "2"));
}

#[test]
fn numbers_without_bounds_accept_any_value() {
    assert!(patch(TEXT, &changes(&[("/params/free", -1e9)])).is_ok());
}

#[test]
fn forbidden_changes_are_refused() {
    for (path, value, reason) in [
        ("/params/a", 9.1, "outside the bounds [0, 9]"),
        ("/params/a", f64::NAN, "finite"),
        ("/params/b", 2.0, "locked"),
        ("/params/c", 1.0, "not a tunable"),
        ("/params/aa", 1.0, "did you mean '/params/a'"),
        ("/params/a/value", 1.0, "not a tunable"),
        ("/params/a/bounds/1", 99.0, "not a tunable"),
        ("/clock/max_steps", 9.0, "not a tunable"),
        // Has a `value`, but it belongs to a rule.
        ("/rules/0/do/0", 9.0, "not a tunable"),
        ("", 9.0, "not a tunable"),
    ] {
        let found = reasons(&[(path, value)]);
        assert!(found[0].contains(reason), "{path}: {found:?}");
    }
}

#[test]
fn a_patch_is_all_or_nothing_and_lists_every_refusal() {
    let found = reasons(&[
        ("/params/a", 2.0),
        ("/params/b", 1.0),
        ("/params/a", 3.0),
        ("/params/c", 1.0),
    ]);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[1].contains("twice"));
    assert!(matches!(patch(TEXT, &[]), Err(PatchError::Rejected(_))));
}

#[test]
fn ids_with_the_same_ending_are_not_confused() {
    let text = TEXT.replace("\"c\": 3", "\"value\": { \"value\": 5 }");
    let patched = patch(&text, &changes(&[("/params/value", 6.0)])).unwrap();
    assert_eq!(
        patched.text,
        text.replace("{ \"value\": 5 }", "{ \"value\": 6 }")
    );
}
