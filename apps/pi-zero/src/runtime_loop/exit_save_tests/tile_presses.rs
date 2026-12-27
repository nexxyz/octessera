//! A tile pressed right before the board exits is in the default patch on disk.
use super::*;

#[test]
fn a_tile_pressed_right_before_exit_is_in_the_default_patch_on_disk() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-exit-save-tile");
    runner.make_deferred_work_due_now();
    let saved_edit =
        adapter.flush_native_persistence_at(&mut playback, &mut runner, Instant::now(), true);
    for message in saved_edit {
        dispatch_runtime_message(&mut playback, &mut runner, &mut adapter, message).unwrap();
    }
    dispatch_runtime_message(
        &mut playback,
        &mut runner,
        &mut adapter,
        HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: Some(false),
        },
    )
    .unwrap();
    let pressed = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();
    assert_ne!(pressed, edited);
    assert!(runner.deferred_work_pending());

    crate::host_power_lifecycle::save_pending_persistence_for_exit(
        &mut playback,
        &mut runner,
        &mut adapter,
    );
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);

    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, pressed);
    let _ = std::fs::remove_dir_all(root);
}
