use super::*;

const DPS: &str = "/params/base_dps";

fn on_disk() -> (tempfile::TempDir, Document) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("game.json");
    let mut document = Document::sample("survivor").unwrap();
    document.save_as(&path).unwrap();
    (folder, document)
}

#[test]
fn shop_numbers_are_placed_by_upgrade_and_tier() {
    let roguelite = Document::sample("roguelite").unwrap();
    let price = Place::Price {
        upgrade: "damage".into(),
        tier: 3,
    };
    assert_eq!(roguelite.place("/shop/damage/costs/2"), Some(price));
    let effect = Place::TierEffect {
        upgrade: "damage".into(),
        stat: "power".into(),
        mode: "percent".into(),
        tier: 6,
    };
    let path = "/shop/damage/effects/0/values/5";
    assert_eq!(roguelite.place(path), Some(effect));
}

#[test]
fn every_tunable_of_every_sample_has_a_place() {
    for (name, _) in SAMPLES {
        let document = Document::sample(name).unwrap();
        for tunable in &document.about.tunables {
            assert!(document.place(&tunable.path).is_some(), "{}", tunable.path);
        }
    }
    let survivor = Document::sample("survivor").unwrap();
    let cell = survivor.place("/tables/wave/1/hp").unwrap();
    let expected = Place::Cell {
        table: "wave".into(),
        from: "180".into(),
        column: "hp".into(),
    };
    assert_eq!(cell, expected);
}

#[test]
fn moving_a_number_back_is_no_change() {
    let mut document = Document::sample("survivor").unwrap();
    let saved = document.saved(DPS).unwrap();
    document.set(DPS, 30.0);
    assert!(document.is_edited() && document.edited().unwrap() != document.original());
    document.set(DPS, saved);
    assert!(!document.is_edited());
    assert_eq!(document.edited().unwrap(), document.original());
}

#[test]
fn saving_keeps_a_backup() {
    let (folder, mut document) = on_disk();
    let before = document.original().to_string();
    document.set(DPS, 30.0);
    let backup = document.save().unwrap();
    assert_eq!(
        (document.saved(DPS), document.is_edited()),
        (Some(30.0), false)
    );
    let backup = std::fs::read_to_string(folder.path().join(backup)).unwrap();
    assert_eq!(backup, before);
}

#[test]
fn a_change_from_outside_is_picked_up() {
    let (_folder, mut document) = on_disk();
    document.set(DPS, 30.0);
    assert!(!document.is_outdated());
    let path = document.path.clone().unwrap();
    let later = SystemTime::now() + std::time::Duration::from_secs(5);
    let write = |text: &str| {
        std::fs::write(&path, text).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(later).unwrap();
    };
    let text = document
        .original()
        .replace("\"value\": 4,", "\"value\": 5,");
    write(&text);
    assert!(document.is_outdated());
    // Saving now would undo the other program's work.
    assert!(document.save().is_err());
    document.reload().unwrap();
    assert_eq!(document.saved("/params/targets_hit"), Some(5.0));
    assert_eq!(document.value(DPS), Some(30.0));

    write("{");
    assert!(document.reload().is_err());
    assert_eq!(document.saved("/params/targets_hit"), Some(5.0));
}
