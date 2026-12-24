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
