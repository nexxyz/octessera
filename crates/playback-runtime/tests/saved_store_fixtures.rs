use serde_json::Value;
use std::fs;
use std::path::Path;

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn assert_round_trips(system: &Value, patch: &Value, name: &str) {
    let full = playback_runtime::compose_local_system_patch_documents(system, patch)
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let split = playback_runtime::split_local_system_patch_documents(&full)
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_eq!(&split.system, system, "{name}: system");
    assert_eq!(&split.patch, patch, "{name}: patch");
}

/// Every released store loads, its default patch and its Library presets, its System unchanged,
/// and saves documents in the current schema: a 0.8.15 patch moves its Link rows' Delay and
/// Retrig into Delay Stamps and its rows and targets to the renamed and moved menu rows on the way.
#[test]
fn every_released_store_loads() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/saved_stores");
    let mut versions = 0;
    for version in fs::read_dir(&root).unwrap() {
        let version = version.unwrap().path();
        let system = read_json(&version.join("system.json"));
        let mut patches = vec![version.join("default.patch.json")];
        if let Ok(presets) = fs::read_dir(version.join("patches")) {
            patches.extend(presets.map(|preset| preset.unwrap().path()).filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            }));
        }
        for path in patches {
            let name = path.display().to_string();
            let patch = read_json(&path);
            let full = playback_runtime::compose_local_system_patch_documents(&system, &patch)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let saved = playback_runtime::split_local_system_patch_documents(&full)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(saved.system, system, "{name}: system");
            assert_round_trips(&saved.system, &saved.patch, &name);
        }
        versions += 1;
    }
    assert!(versions > 0, "no saved stores under {}", root.display());
}

/// Every full config kept in the repository is already in the current schema: it splits into
/// documents that load back unchanged, with no added or retired key to fill in or drop.
#[test]
fn every_in_repo_config_is_in_the_current_schema() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scenario =
        read_json(&root.join("apps/desktop/src-tauri/tests/e2e/fixtures/scenario_patch.json"));
    for (name, full) in [
        ("pi defaults", playback_runtime::pi_default_config()),
        (
            "desktop defaults",
            playback_runtime::desktop_default_config(),
        ),
        ("e2e scenario patch", scenario),
    ] {
        let documents = playback_runtime::split_system_patch_documents(&full)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_round_trips(&documents.system, &documents.patch, name);
    }
}
