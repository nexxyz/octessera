use super::*;
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn temp_dir(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "octessera-preset-files-{prefix}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn case_sensitive(dir: &Path) -> bool {
    let probe = dir.join("case-probe");
    fs::write(&probe, "").unwrap();
    let sensitive = !dir.join("CASE-PROBE").exists();
    fs::remove_file(probe).unwrap();
    sensitive
}

fn stored(dir: &Path, name: &str) -> Option<serde_json::Value> {
    crate::read_json_file(&preset_path(dir, name).unwrap()).unwrap()
}

#[test]
fn preset_names_that_are_unsafe_as_file_names_are_refused() {
    let dir = temp_dir("unsafe");
    assert!(is_valid_preset_name("safe preset.1"));
    for name in [
        "../default",
        "presets/evil",
        r"C:\x",
        "",
        "   ",
        " bad",
        "bad ",
        "bad.",
        "bad/name",
        r"bad\name",
        "bad:name",
        "bad<name>",
        "bad>name",
        "bad\"name",
        "bad|name",
        "bad?name",
        "bad*name",
        "bad\nname",
        "CON",
        "nul.json",
        "COM1",
        "LPT9.txt",
    ] {
        assert!(!is_valid_preset_name(name), "{name:?}");
        assert!(preset_path(&dir, name).is_err(), "path {name:?}");
        assert!(
            save_preset(&dir, name, &json!({})).is_err(),
            "save {name:?}"
        );
        assert!(delete_preset(&dir, name).is_err(), "delete {name:?}");
    }
    assert!(!dir.join("patches").exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn presets_list_in_byte_order_without_other_files() {
    let dir = temp_dir("list");
    let patches = dir.join("patches");
    fs::create_dir_all(patches.join("folder.json")).unwrap();
    for name in ["beta", "Alpha", "10", "9", " bad ", "CON"] {
        fs::write(patches.join(format!("{name}.json")), "{}").unwrap();
    }
    fs::write(patches.join(".Song.json.tmp-1-2"), "{\"half").unwrap();
    fs::write(patches.join("notes.txt"), "").unwrap();
    fs::write(dir.join("Root.json"), "{}").unwrap();

    assert_eq!(list_presets(&dir).unwrap(), ["10", "9", "Alpha", "beta"]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_missing_preset_is_absent_everywhere() {
    let dir = temp_dir("missing");
    assert_eq!(list_presets(&dir).unwrap(), Vec::<String>::new());
    assert!(!preset_exists(&dir, "Gone").unwrap());
    assert_eq!(stored(&dir, "Gone"), None);
    assert!(!delete_preset(&dir, "Gone").unwrap());
    assert_eq!(
        rename_preset(&dir, "Gone", "New").unwrap_err(),
        "Rename Gone failed: preset does not exist"
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn save_rename_and_delete_keep_each_presets_content() {
    let dir = temp_dir("round-trip");
    assert!(!save_preset(&dir, "Jam", &json!({ "take": 1 })).unwrap());
    assert!(!save_preset(&dir, "Other", &json!({ "take": 2 })).unwrap());
    assert!(preset_exists(&dir, "Jam").unwrap());
    assert!(!save_preset(&dir, "Jam", &json!({ "take": 3 })).unwrap());
    assert_eq!(stored(&dir, "Jam"), Some(json!({ "take": 3 })));

    assert!(rename_target_taken(&dir, "Jam", "Other").unwrap());
    assert!(!rename_target_taken(&dir, "Jam", "New").unwrap());
    assert!(!rename_preset(&dir, "Jam", "Other").unwrap());
    assert_eq!(list_presets(&dir).unwrap(), ["Other"]);
    assert_eq!(stored(&dir, "Other"), Some(json!({ "take": 3 })));

    assert!(delete_preset(&dir, "Other").unwrap());
    assert!(list_presets(&dir).unwrap().is_empty());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn names_differing_only_in_case_follow_the_file_system() {
    let dir = temp_dir("case");
    save_preset(&dir, "Song", &json!({ "take": 1 })).unwrap();
    save_preset(&dir, "bar", &json!({ "take": 2 })).unwrap();

    if case_sensitive(&dir) {
        assert!(!preset_exists(&dir, "song").unwrap());
        assert!(!rename_target_taken(&dir, "bar", "SONG").unwrap());
        assert!(!save_preset(&dir, "song", &json!({ "take": 3 })).unwrap());
        assert_eq!(list_presets(&dir).unwrap(), ["Song", "bar", "song"]);
        assert!(delete_preset(&dir, "song").unwrap());
        assert_eq!(stored(&dir, "Song"), Some(json!({ "take": 1 })));
    } else {
        assert!(preset_exists(&dir, "song").unwrap());
        assert!(rename_target_taken(&dir, "bar", "SONG").unwrap());
        assert!(!rename_target_taken(&dir, "Song", "SONG").unwrap());
        assert!(save_preset(&dir, "song", &json!({ "take": 3 })).unwrap());
        assert_eq!(list_presets(&dir).unwrap(), ["bar", "song"]);
        assert!(delete_preset(&dir, "Song").unwrap());
        assert_eq!(stored(&dir, "song"), Some(json!({ "take": 3 })));
        assert!(rename_preset(&dir, "bar", "SONG").unwrap());
        assert_eq!(list_presets(&dir).unwrap(), ["SONG"]);
        assert_eq!(stored(&dir, "SONG"), Some(json!({ "take": 2 })));
        assert!(!rename_preset(&dir, "SONG", "Song").unwrap());
        assert_eq!(list_presets(&dir).unwrap(), ["Song"]);
    }
    let _ = fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn a_save_into_an_unwritable_folder_fails_and_keeps_the_stored_preset() {
    use std::os::unix::fs::PermissionsExt;

    let dir = temp_dir("unwritable");
    save_preset(&dir, "Song", &json!({ "take": 1 })).unwrap();
    let patches = dir.join("patches");
    let before = fs::read(patches.join("Song.json")).unwrap();
    fs::set_permissions(&patches, fs::Permissions::from_mode(0o555)).unwrap();
    let writable = fs::write(patches.join("probe"), "").is_ok();

    let result = save_preset(&dir, "Song", &json!({ "take": 2 }));

    fs::set_permissions(&patches, fs::Permissions::from_mode(0o755)).unwrap();
    if !writable {
        assert!(result.unwrap_err().contains("Song.json"));
        assert_eq!(fs::read(patches.join("Song.json")).unwrap(), before);
        assert_eq!(list_presets(&dir).unwrap(), ["Song"]);
        assert_eq!(fs::read_dir(&patches).unwrap().count(), 1);
    }
    let _ = fs::remove_dir_all(dir);
}
