//! Patch saves next to a System save or edit: the patch edit is saved by its own path whatever
//! the System does meanwhile.
use super::{edited_store, EditedStore};
use crate::runtime_dispatch::{dispatch_runtime_message, process_runtime_output};
use playback_runtime::HostMessage;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// A runner whose System save of Perf. Mode the store worker has finished but the loop has not
/// read back yet, with the patch edit of `edited_store` still waiting for its autosave.
fn finished_system_save(name: &str) -> EditedStore {
    let mut store = edited_store(name);
    put_back_the_factory_store(&store.default_path);
    save_perf_mode(&mut store);
    crate::pi_store_test_support::wait_for_store_worker(&store.adapter.core.platform_service);
    store
}

/// Edits Perf. Mode, which sends its System save to the store worker.
fn save_perf_mode(store: &mut EditedStore) {
    let EditedStore {
        playback,
        runner,
        adapter,
        ..
    } = store;
    runner.test_focus_menu_item("sound.optimizeFor").unwrap();
    for input in [
        json!({"type":"encoder_press","id":"main"}),
        json!({"type":"encoder_turn","id":"main","delta":1}),
        json!({"type":"encoder_press","id":"main"}),
        json!({"type":"encoder_turn","id":"main","delta":1}),
        json!({"type":"encoder_press","id":"main"}),
    ] {
        dispatch_runtime_message(
            playback,
            runner,
            adapter,
            HostMessage::DeviceInput {
                input,
                request_snapshot: Some(false),
            },
        )
        .unwrap();
    }
    let output = playback
        .dispatch_runner_messages(runner.messages_with_snapshot().unwrap(), runner, adapter)
        .unwrap();
    process_runtime_output(playback, runner, adapter, output).unwrap();
}

fn assert_exit_saved_both(store: EditedStore) {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = store;
    crate::host_power_lifecycle::save_pending_persistence_for_exit_within(
        &mut playback,
        &mut runner,
        &mut adapter,
        Duration::from_secs(1),
    );
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);

    let system_path = default_path.with_file_name("system.json");
    let system: Value = serde_json::from_slice(&std::fs::read(system_path).unwrap()).unwrap();
    assert_eq!(
        system["runtimeConfig"]["sound"]["optimizeFor"],
        json!("capacity")
    );
    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, edited);
    let _ = std::fs::remove_dir_all(root);
}

/// A System save the worker finished but the loop has not read back yet still counts as a
/// pending write in the runner; the exit reads it back first, so the patch edit is still saved.
#[test]
fn the_exit_save_writes_the_last_edit_behind_a_finished_system_save() {
    assert_exit_saved_both(finished_system_save("octessera-exit-save-behind-system"));
}

/// A System save the store worker has not started when the exit's wait runs out still holds
/// the runner's one pending write; the patch edit queues behind it anyway and is saved.
#[test]
fn the_exit_save_writes_the_last_edit_behind_an_unfinished_system_save() {
    let mut store = edited_store("octessera-exit-save-behind-unfinished-system");
    put_back_the_factory_store(&store.default_path);
    let release_tx = super::hold_store_worker(&store.adapter);
    save_perf_mode(&mut store);
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = store;
    assert!(adapter
        .core
        .platform_service
        .native_default_write()
        .is_none());
    assert!(runner.owes_default_autosave());
    assert!(runner
        .persistence_intent_at(Instant::now() + Duration::from_secs(3600))
        .is_none());

    super::save_for_exit_releasing_after(&mut playback, &mut runner, &mut adapter, release_tx, 3);

    let system_path = default_path.with_file_name("system.json");
    let system: Value = serde_json::from_slice(&std::fs::read(system_path).unwrap()).unwrap();
    assert_eq!(
        system["runtimeConfig"]["sound"]["optimizeFor"],
        json!("capacity")
    );
    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, edited);
    let _ = std::fs::remove_dir_all(root);
}

/// A System edit moves the config revision on while the patch still waits for its autosave;
/// the autosave then writes the patch instead of stopping the app on a revision mismatch.
#[test]
fn a_system_edit_while_the_patch_waits_for_its_autosave_still_saves_the_patch() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-autosave-after-system-edit");
    put_back_the_factory_store(&default_path);
    runner.test_focus_menu_item("masterVolume").unwrap();
    for input in [
        json!({"type":"encoder_press","id":"main"}),
        json!({"type":"encoder_turn","id":"main","delta":-1}),
        json!({"type":"encoder_press","id":"main"}),
    ] {
        dispatch_runtime_message(
            &mut playback,
            &mut runner,
            &mut adapter,
            HostMessage::DeviceInput {
                input,
                request_snapshot: Some(false),
            },
        )
        .unwrap();
    }
    let output = playback
        .dispatch_runner_messages(
            runner.messages_with_snapshot().unwrap(),
            &mut runner,
            &mut adapter,
        )
        .unwrap();
    process_runtime_output(&mut playback, &mut runner, &mut adapter, output).unwrap();
    for seconds in [1, 2, 4, 8, 16] {
        let at = Instant::now() + Duration::from_secs(seconds);
        for message in adapter.flush_native_persistence_at(&mut playback, &mut runner, at, false) {
            dispatch_runtime_message(&mut playback, &mut runner, &mut adapter, message).unwrap();
        }
    }
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);
    for message in adapter.drain_platform_results_for_runner(&mut runner, 64) {
        dispatch_runtime_message(&mut playback, &mut runner, &mut adapter, message).unwrap();
    }

    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, edited);
    let system_path = default_path.with_file_name("system.json");
    let system: Value = serde_json::from_slice(&std::fs::read(system_path).unwrap()).unwrap();
    assert_eq!(
        system["runtimeConfig"]["masterVolume"],
        runner.test_config_payload()["runtimeConfig"]["masterVolume"]
    );
    assert!(!runner.owes_default_autosave());
    let _ = std::fs::remove_dir_all(root);
}

/// A System save needs a default patch on disk; `edited_store` removed it.
fn put_back_the_factory_store(default_path: &std::path::Path) {
    let full_default: Value = serde_json::from_str(include_str!(
        "../../../../../config/generated/pi/default.json"
    ))
    .unwrap();
    crate::pi_store_test_support::write_pair(default_path.parent().unwrap(), &full_default);
}

/// A Perf. Mode value still open for edit when the exit comes does not hold the patch's save
/// back; the value is not part of the patch.
#[test]
fn the_exit_save_writes_the_patch_while_perf_mode_is_open_for_edit() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-exit-save-perf-mode-open");
    runner.test_focus_menu_item("sound.optimizeFor").unwrap();
    for input in [
        json!({"type":"encoder_press","id":"main"}),
        json!({"type":"encoder_turn","id":"main","delta":1}),
    ] {
        dispatch_runtime_message(
            &mut playback,
            &mut runner,
            &mut adapter,
            HostMessage::DeviceInput {
                input,
                request_snapshot: Some(false),
            },
        )
        .unwrap();
    }

    crate::host_power_lifecycle::save_pending_persistence_for_exit_within(
        &mut playback,
        &mut runner,
        &mut adapter,
        Duration::from_secs(1),
    );
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);

    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, edited);
    let _ = std::fs::remove_dir_all(root);
}
