use super::*;
use crate::NativeRunnerConfig;
use serde_json::json;
use std::path::Path;

fn runner_and_patch(bpm: u64) -> (NativeRunner, Value) {
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut patch = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();
    patch["runtimeConfig"]["transport"]["bpm"] = json!(bpm);
    (runner, patch)
}

#[test]
fn a_load_takes_the_kept_preparation_of_its_own_patch_and_system() {
    let (mut runner, patch) = runner_and_patch(97);
    runner.prepare_patch_load(&patch).unwrap();
    let system = SystemPersistenceState::system_document(&runner).unwrap();

    let (prepared, taken_system) = runner.take_prepared_patch_load(patch.clone()).unwrap();

    assert_eq!(prepared, prepare_patch_on_system(&patch, &system).unwrap());
    assert_eq!(taken_system, system);
    assert!(runner.prepared_patch_load.is_none());
}

#[test]
fn a_load_prepares_afresh_when_its_patch_or_the_system_changed_since() {
    let (mut runner, patch) = runner_and_patch(97);
    runner.prepare_patch_load(&patch).unwrap();
    let mut other = patch.clone();
    other["runtimeConfig"]["transport"]["bpm"] = json!(98);

    let (prepared, _) = runner.take_prepared_patch_load(other).unwrap();

    assert_eq!(prepared.payload["runtimeConfig"]["transport"]["bpm"], 98);

    runner.prepare_patch_load(&patch).unwrap();
    runner.display.ui.master_volume = 37;

    let (prepared, system) = runner.take_prepared_patch_load(patch).unwrap();

    assert_eq!(system["runtimeConfig"]["masterVolume"], 37);
    assert_eq!(prepared.payload["runtimeConfig"]["masterVolume"], 37);
}

#[test]
fn a_refused_patch_keeps_no_preparation() {
    let (mut runner, patch) = runner_and_patch(97);
    runner.prepare_patch_load(&patch).unwrap();

    assert!(runner
        .prepare_patch_load(&json!({ "kind": "nonsense" }))
        .is_err());

    assert!(runner.prepared_patch_load.is_none());
}

/// A load prepares on the runner's own System document, which every released store's runner
/// builds the same as the System half of its full config.
#[test]
fn every_released_store_prepares_on_the_system_of_its_full_config() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/saved_stores");
    for version in std::fs::read_dir(&root).unwrap() {
        let version = version.unwrap().path();
        let read = |name: &str| -> Value {
            serde_json::from_slice(&std::fs::read(version.join(name)).unwrap()).unwrap()
        };
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner
            .apply_config_payload(
                compose_system_patch_documents(&read("system.json"), &read("default.patch.json"))
                    .unwrap(),
            )
            .unwrap();

        assert_eq!(
            SystemPersistenceState::system_document(&runner).unwrap(),
            system_document(&runner.config_payload()).unwrap(),
            "{}",
            version.display()
        );
    }
}
