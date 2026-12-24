use super::*;

const MODEL: &str = r#"{ "schema_version": 1,
  "clock": { "step": 1, "max_steps": 5, "timeout_outcome": "x" },
  "params": { "a": { "value": 1, "bounds": [0, 9] } }, "rules": [] }
"#;

fn change(value: f64) -> [Change; 1] {
    [Change {
        path: "/params/a".into(),
        value,
    }]
}

fn hash(text: &str) -> String {
    Model::from_json(text).unwrap().hash().to_owned()
}

fn setup() -> (tempfile::TempDir, Folder) {
    let outer = tempfile::tempdir().unwrap();
    let served = outer.path().join("served");
    fs::create_dir(&served).unwrap();
    fs::write(served.join("m.json"), MODEL).unwrap();
    fs::write(outer.path().join("secret.json"), MODEL).unwrap();
    let folder = Folder::new(&served).unwrap();
    (outer, folder)
}

fn names(folder: &Folder) -> Vec<String> {
    let entries = fs::read_dir(&folder.root).unwrap();
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn only_json_files_inside_the_folder_can_be_read() {
    let (outer, folder) = setup();
    fs::write(folder.root.join("notes.txt"), "x").unwrap();
    fs::create_dir(folder.root.join("dir.json")).unwrap();
    assert!(folder.read("m.json").is_ok());
    assert!(folder.read("./m.json").is_ok());
    let absolute = outer.path().join("secret.json");
    for path in [
        "../secret.json",
        absolute.to_str().unwrap(),
        "notes.txt",
        "dir.json",
        "missing.json",
        "",
        ".",
    ] {
        let error = folder.read(path).unwrap_err().to_string();
        assert!(
            error.contains("inside the served folder"),
            "{path}: {error}"
        );
    }
}

#[cfg(unix)]
#[test]
fn links_cannot_lead_outside() {
    let (outer, folder) = setup();
    let secret = outer.path().join("secret.json");
    std::os::unix::fs::symlink(secret, folder.root.join("link.json")).unwrap();
    std::os::unix::fs::symlink(outer.path(), folder.root.join("up")).unwrap();
    assert!(folder.read("link.json").is_err());
    assert!(folder.read("up/secret.json").is_err());
    let hash = hash(MODEL);
    assert!(folder.write("link.json", &hash, &change(2.0)).is_err());
}

#[test]
fn huge_files_are_refused() {
    let (_outer, folder) = setup();
    let file = fs::File::create(folder.root.join("big.json")).unwrap();
    file.set_len(MAX_BYTES + 1).unwrap();
    let error = folder.read("big.json").unwrap_err().to_string();
    assert!(error.contains("larger than 4 MB"), "{error}");
}

#[test]
fn a_patch_replaces_the_file_and_keeps_a_backup() {
    let (_outer, folder) = setup();
    let old = hash(MODEL);
    let written = folder.write("m.json", &old, &change(2.5)).unwrap();
    let expected = MODEL.replace("\"value\": 1,", "\"value\": 2.5,");
    assert_eq!(folder.read("m.json").unwrap(), expected);
    assert_eq!(written.backup, format!("m.json.{old}.bak"));
    let backup = fs::read_to_string(folder.root.join(&written.backup)).unwrap();
    assert_eq!(backup, MODEL);
    // No temporary file is left behind.
    assert_eq!(names(&folder), ["m.json".to_owned(), written.backup]);
}

#[test]
fn a_stale_hash_writes_nothing() {
    let (_outer, folder) = setup();
    let old = hash(MODEL);
    let edited = MODEL.replace("\"max_steps\": 5", "\"max_steps\": 6");
    fs::write(folder.root.join("m.json"), &edited).unwrap();
    let error = folder.write("m.json", &old, &change(2.0)).unwrap_err();
    assert!(error.to_string().contains("has changed"), "{error}");
    assert_eq!(folder.read("m.json").unwrap(), edited);
    assert_eq!(names(&folder), ["m.json"]);
}

#[test]
fn a_refused_patch_writes_nothing() {
    let (_outer, folder) = setup();
    let error = folder.write("m.json", &hash(MODEL), &change(10.0));
    assert!(
        error
            .unwrap_err()
            .to_string()
            .contains("outside the bounds")
    );
    assert_eq!(folder.read("m.json").unwrap(), MODEL);
    assert_eq!(names(&folder), ["m.json"]);
}

#[test]
fn backups_are_never_overwritten() {
    let (_outer, folder) = setup();
    let old = hash(MODEL);
    folder.write("m.json", &old, &change(2.0)).unwrap();
    // The same content with other whitespace has the same hash.
    let respaced = MODEL.replace("  ", " ");
    fs::write(folder.root.join("m.json"), &respaced).unwrap();
    let second = folder.write("m.json", &old, &change(3.0)).unwrap();
    assert_eq!(second.backup, format!("m.json.{old}-2.bak"));
    let first = fs::read_to_string(folder.root.join(format!("m.json.{old}.bak")));
    assert_eq!(first.unwrap(), MODEL);
}

#[test]
fn a_rewrite_needs_a_valid_model_and_keeps_a_backup() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("m.json");
    fs::write(&file, MODEL).unwrap();
    let hash = Model::from_json(MODEL).unwrap().hash().to_string();
    let files = Folder::new(folder.path()).unwrap();
    assert!(files.rewrite("m.json", &hash, "{}").is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), MODEL);

    let new = MODEL.replace("\"max_steps\": 5", "\"max_steps\": 6");
    let backup = files.rewrite("m.json", &hash, &new).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), new);
    assert_eq!(
        fs::read_to_string(folder.path().join(backup)).unwrap(),
        MODEL
    );
    // The file is no longer the version that the caller saw.
    assert!(files.rewrite("m.json", &hash, MODEL).is_err());
}
