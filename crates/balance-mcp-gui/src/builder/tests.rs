use super::form::{add_stage, identifier, to_json};
use super::*;

#[test]
fn every_template_starts_without_problems_and_keeps_its_order() {
    for (name, model) in SAMPLES {
        let draft = from_template(model).unwrap();
        assert!(draft.problems.is_empty(), "{name}: {:?}", draft.problems);
        let before = Model::from_json(model).unwrap();
        let after = Model::from_json(&draft.text()).unwrap();
        assert_eq!(before.tunables(), after.tunables());
    }
}

#[test]
fn a_mistake_is_reported_and_can_be_undone() {
    let mut draft = Draft::new(SAMPLES[0].1).unwrap();
    draft.json["targets"][0]["outcome"] = "victory".into();
    draft.check();
    assert!(
        draft.problems[0].contains("/targets/0"),
        "{:?}",
        draft.problems
    );
    // The lists to choose from must not vanish because of it.
    assert!(draft.about.is_some());
    draft.json["targets"][0]["outcome"] = "win".into();
    draft.check();
    assert!(draft.problems.is_empty());
}

#[test]
fn a_new_stage_follows_the_last_one() {
    let mut draft = Draft::new(SAMPLES[0].1).unwrap();
    let rows = draft.json["tables"]["wave"].as_array_mut().unwrap();
    add_stage(rows);
    assert_eq!((rows.len(), &rows[3]["from"]), (4, &serde_json::json!(660)));
    draft.check();
    assert!(draft.problems.is_empty());
}

#[test]
fn names_and_numbers_fit_the_format() {
    assert_eq!(identifier("Çift Şimşek Kılıcı"), "Cift_Simsek_Kilici");
    assert_eq!(identifier("2x"), "_2x");
    assert_eq!(
        (to_json(5.0).to_string(), to_json(0.5).to_string()),
        ("5".into(), "0.5".into())
    );
    assert_eq!(file_name("Zindan Koşusu!"), "zindan-koşusu.json");
    assert_eq!(file_name("  "), "model.json");
}
