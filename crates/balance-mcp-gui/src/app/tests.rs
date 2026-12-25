use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::*;

fn prefs(language: Language) -> Prefs {
    Prefs {
        language,
        runs: 1_000,
        animate: false,
        last: None,
        colours: 0,
    }
}

/// Dialogs need a frame to be opened and another to find their size.
fn settle(harness: &mut Harness<'static, App>) {
    // A dialog needs a few frames to find its size.
    for _ in 0..8 {
        harness.step();
    }
}

fn window(app: App) -> Harness<'static, App> {
    let builder = Harness::builder().with_size([1280.0, 860.0]);
    let mut harness = builder.build_ui_state(|ui, app: &mut App| app.frame(ui), app);
    crate::theme::apply(&harness.ctx);
    wait(&mut harness);
    harness
}

/// Runs frames until all background work is done.
fn wait(harness: &mut Harness<'static, App>) {
    // A click takes a few frames to arrive.
    settle(harness);
    let started = Instant::now();
    loop {
        harness.step();
        let app = harness.state();
        if app.now.is_some() && app.simulating.is_none() && app.analysing.is_none() {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "still working");
        std::thread::sleep(Duration::from_millis(5));
    }
    harness.step();
}

#[test]
fn a_file_that_cannot_be_opened_is_explained() {
    let app = App::new(prefs(Language::English), Some("missing.json".into()));
    assert!(matches!(app.notice, Some(Notice::Bad(_))));
    assert_eq!(app.document.title, "survivor.json");
    window(app).get_by_label("×");
}

#[test]
fn the_king_comments_below_the_plain_verdict() {
    let harness = window(App::new(prefs(Language::Turkish), None));
    harness.get_by_label("Henüz dengeli değil");
    let app = harness.state();
    let comment = app.trip.comment(Language::Turkish, Verdict::Fail);
    harness.get_by_label(comment);
}

fn dropped(harness: &mut Harness<'static, App>, name: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../models")
        .join(name);
    harness.state_mut().actions.push(Action::Drop(path));
    harness.step();
    wait(harness);
}

#[test]
fn a_dropped_model_opens_and_changes_the_colours() {
    let mut harness = window(App::new(prefs(Language::Turkish), None));
    dropped(&mut harness, "duel.json");
    let app = harness.state();
    assert_eq!(app.document.title, "duel.json");
    assert_eq!((app.liquid.colours(), app.prefs.colours), (1, 1));
}

#[test]
fn the_notch_can_be_clicked_in_either_language() {
    for language in Language::ALL {
        let mut harness = window(App::new(prefs(language), None));
        // Nothing opens in a test, but the place has to be there and be a button.
        let label = language.text().open_hint;
        let notch = harness.get_by_role_and_label(egui::accesskit::Role::Button, label);
        assert!(notch.rect().top() < 60.0);
        harness.step();
    }
}

#[test]
fn a_file_that_is_no_model_changes_nothing() {
    let mut harness = window(App::new(prefs(Language::Turkish), None));
    dropped(&mut harness, "../README.md");
    dropped(&mut harness, "missing.json");
    let app = harness.state();
    assert_eq!(app.document.title, "survivor.json");
    assert_eq!(app.liquid.colours(), 0);
    assert!(matches!(app.notice, Some(Notice::Bad(_))));
}

#[test]
fn a_file_held_over_the_window_is_invited() {
    let mut harness = window(App::new(prefs(Language::Turkish), None));
    let hold = |name: &str| egui::HoveredFile {
        path: Some(name.into()),
        ..Default::default()
    };
    harness.input_mut().hovered_files = vec![hold("my.JSON")];
    harness.step();
    harness.get_by_label("Modeli buraya bırak");
    harness.input_mut().hovered_files = vec![hold("king.png")];
    harness.step();
    harness.get_by_label("Yalnızca .json modelleri açılabilir");
    harness.input_mut().hovered_files.clear();
    harness.step();
    harness.get_by_label("Henüz dengeli değil");
}

#[test]
fn a_closed_shop_is_pointed_out_until_it_is_clicked_away() {
    const CLOSED: &str = r#"{
        "schema_version": 1,
        "clock": { "step": 1, "max_steps": 1, "timeout_outcome": "end" },
        "state": { "gold": 5 },
        "shop": { "blade": { "currency": "gold", "costs": [1] } },
        "rules": []
    }"#;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("closed.json");
    std::fs::write(&path, CLOSED).unwrap();
    let mut harness = window(App::new(prefs(Language::Turkish), Some(path)));
    let warning = Language::Turkish.text().shop_is_closed;
    harness.get_by_label(warning);
    harness.get_by_label("×").click();
    settle(&mut harness);
    assert!(harness.query_by_label(warning).is_none());
    // The same model opened again is a new chance to see it.
    dropped(&mut harness, "roguelite.json");
    assert!(harness.query_by_label(warning).is_none());
    let path = folder.path().join("closed.json");
    harness.state_mut().actions.push(Action::Drop(path));
    settle(&mut harness);
    harness.get_by_label(warning);
}

#[test]
fn trying_a_number_changes_the_result_but_not_the_file() {
    let mut harness = window(App::new(prefs(Language::English), None));
    harness.get_by_label("Not balanced yet");
    let before = harness.state().now.as_ref().unwrap().report.outcomes["win"].share;
    let app = harness.state_mut();
    app.actions
        .push(Action::Set("/params/contact".into(), 0.01));
    wait(&mut harness);
    let app = harness.state();
    assert!(app.now.as_ref().unwrap().report.outcomes["win"].share > before + 0.3);
    let baseline = &app.baseline.as_ref().unwrap().report;
    assert_eq!(baseline.outcomes["win"].share, before);
    assert!(app.document.is_edited());
    harness.get_by_label("Undo all").click();
    harness.step();
    wait(&mut harness);
    assert!(!harness.state().document.is_edited());
}

#[test]
fn only_the_latest_slider_position_counts() {
    let mut harness = window(App::new(prefs(Language::English), None));
    for step in 1..=40 {
        let value = 0.02 - f64::from(step) * 0.0002;
        harness
            .state_mut()
            .actions
            .push(Action::Set("/params/contact".into(), value));
        harness.step();
    }
    wait(&mut harness);
    let app = harness.state();
    let text = app.document.edited().unwrap();
    let hash = balance_mcp_core::Model::from_json(&text)
        .unwrap()
        .hash()
        .to_string();
    assert_eq!(app.now.as_ref().unwrap().report.model_hash, hash);
}

#[test]
fn every_analysis_can_be_started_and_shown_in_both_languages() {
    for language in Language::ALL {
        let mut app = App::new(prefs(language), None);
        app.actions = vec![Action::Sample("duel")];
        let mut harness = window(app);
        let text = language.text();
        for tab in [Tab::Suggest, Tab::Sensitivity, Tab::Policies] {
            harness.state_mut().tab = tab;
            harness.step();
            harness.get_by_label(text.analyse).click();
            harness.step();
            wait(&mut harness);
        }
        harness.state_mut().tab = Tab::Run;
        harness.step();
        harness.get_by_label(text.show).click();
        harness.step();
        wait(&mut harness);
        let found = &harness.state().findings;
        assert!(found.suggestions.is_some() && found.sensitivity.is_some());
        assert!(found.policies.is_some() && found.trace.is_some());
        assert!(harness.state().notice.is_none());
    }
}

#[test]
fn player_profiles_are_played_and_shown_in_both_languages() {
    for language in Language::ALL {
        let mut app = App::new(prefs(language), None);
        app.actions = vec![Action::Sample("roguelite")];
        let mut harness = window(app);
        harness.state_mut().policy = Some("parry_addict".into());
        let text = language.text();
        // Both a number with a slider and one that the player replaces.
        harness.run_steps(3);
        let note = format!("{} {}", text.profile_uses, text.number(0.95));
        harness.get_by_label(&note);
        for tab in [Tab::Sensitivity, Tab::Policies] {
            harness.state_mut().tab = tab;
            harness.step();
            harness.get_by_label(text.analyse).click();
            harness.step();
            wait(&mut harness);
        }
        harness.get_by_label(text.maxed_hint);
        harness.state_mut().tab = Tab::Run;
        harness.step();
        harness.get_by_label(text.show).click();
        harness.step();
        wait(&mut harness);
        let first = format!("{} damage 1", text.bought);
        assert!(harness.get_all_by_label(&first).next().is_some());
        let app = harness.state();
        let ranked = &app.findings.sensitivity.as_ref().unwrap().value;
        assert_eq!(ranked.fixed_by_profile.len(), 2);
        assert!(app.notice.is_none());
    }
}

#[test]
fn a_suggestion_can_be_tried() {
    let mut harness = window(App::new(prefs(Language::Turkish), None));
    harness.state_mut().tab = Tab::Suggest;
    harness.step();
    harness.get_by_label("Hesapla").click();
    harness.step();
    wait(&mut harness);
    harness
        .get_all_by_label("Bu sayıları dene")
        .next()
        .unwrap()
        .click();
    harness.step();
    wait(&mut harness);
    assert!(harness.state().document.is_edited());
    assert_eq!(harness.state().tab, Tab::Results);
}

#[test]
fn a_new_model_starts_from_a_template() {
    let mut harness = window(App::new(prefs(Language::English), None));
    harness.state_mut().actions.push(Action::New);
    settle(&mut harness);
    harness.get_by_label("Turn-based duel").click();
    settle(&mut harness);
    harness.get_by_label("Try it").click();
    harness.step();
    wait(&mut harness);
    let app = harness.state();
    assert!(app.builder.is_none());
    assert!(app.document.about.outcomes.contains(&"knight_wins".into()));
    assert_eq!(app.document.path, None);
}

#[test]
fn unsaved_numbers_are_not_thrown_away_without_asking() {
    let mut harness = window(App::new(prefs(Language::English), None));
    let app = harness.state_mut();
    app.actions
        .push(Action::Set("/params/contact".into(), 0.01));
    app.actions.push(Action::Sample("gacha"));
    settle(&mut harness);
    harness.get_by_label("Discard your changes?");
    assert_eq!(harness.state().document.title, "survivor.json");
    harness.get_by_label("Discard").click();
    harness.step();
    wait(&mut harness);
    assert_eq!(harness.state().document.title, "gacha.json");
}
