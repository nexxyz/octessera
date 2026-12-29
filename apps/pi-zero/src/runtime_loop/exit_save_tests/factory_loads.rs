//! A Factory Patch confirmed right before the board exits is in the default patch on disk.
use super::*;

fn local_patch(runner: &NativeRunner) -> Value {
    runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap()
}

/// Saves the edited patch and reads the result back, so the load has nothing to save first and
/// waits for its build.
fn confirm_factory_patch(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    runner.make_deferred_work_due_now();
    let mut messages = adapter.flush_native_persistence_at(playback, runner, Instant::now(), true);
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);
    messages.extend(adapter.drain_platform_results_for_runner(runner, 64));
    runner.test_focus_menu_item("factory.load").unwrap();
    messages.extend(
        [
            json!({ "type": "encoder_press", "id": "main" }),
            json!({ "type": "encoder_turn", "id": "main", "delta": 1 }),
            json!({ "type": "encoder_press", "id": "main" }),
        ]
        .map(|input| HostMessage::DeviceInput {
            input,
            request_snapshot: Some(false),
        }),
    );
    for message in messages {
        dispatch_runtime_message(playback, runner, adapter, message).unwrap();
    }
}

#[test]
fn a_factory_patch_confirmed_right_before_exit_is_in_the_default_patch_on_disk() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-exit-save-factory");
    confirm_factory_patch(&mut playback, &mut runner, &mut adapter);
    assert!(runner.deferred_work_pending());
    assert_eq!(local_patch(&runner), edited, "the build still waits");

    crate::host_power_lifecycle::save_pending_persistence_for_exit(
        &mut playback,
        &mut runner,
        &mut adapter,
    );
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);

    let factory = local_patch(&runner);
    assert_ne!(factory, edited);
    assert_eq!(
        factory["runtimeConfig"]["layers"][1]["build"]["behaviorId"],
        "sequencer"
    );
    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, factory);
    let _ = std::fs::remove_dir_all(root);
}
