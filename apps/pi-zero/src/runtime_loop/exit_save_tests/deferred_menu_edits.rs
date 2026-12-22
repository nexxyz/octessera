//! A menu edit still waiting in the runner's deferred apply when the board exits is applied
//! and lands in the default patch on disk.
use super::*;

/// Leaves a layer 0 name edit waiting in the runner's deferred menu apply.
fn defer_layer_name_edit(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    runner.test_focus_menu_item("layers.0.name").unwrap();
    for input in [
        json!({"type":"encoder_press","id":"main"}),
        json!({"type":"encoder_turn","id":"main","delta":1}),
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
    assert!(runner.menu_work_pending());
}

fn runner_patch(runner: &NativeRunner) -> Value {
    runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap()
}

fn layer_name(patch: &Value) -> &Value {
    &patch["runtimeConfig"]["layers"][0]["name"]
}

#[test]
fn a_deferred_menu_edit_pending_at_exit_is_in_the_default_patch_on_disk() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-exit-save-menu");
    defer_layer_name_edit(&mut playback, &mut runner, &mut adapter);

    crate::host_power_lifecycle::save_pending_persistence_for_exit(
        &mut playback,
        &mut runner,
        &mut adapter,
    );
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);

    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(layer_name(&saved), layer_name(&runner_patch(&runner)));
    assert_ne!(layer_name(&saved), layer_name(&edited));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_deferred_menu_edit_still_lands_at_exit_while_a_power_request_is_pending() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-exit-save-menu-power");
    defer_layer_name_edit(&mut playback, &mut runner, &mut adapter);
    adapter.test_set_power_request(crate::power_lifecycle::PowerAction::Shutdown);
    assert!(adapter.shutdown_pending());

    crate::host_power_lifecycle::save_pending_persistence_for_exit(
        &mut playback,
        &mut runner,
        &mut adapter,
    );
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);

    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(layer_name(&saved), layer_name(&runner_patch(&runner)));
    assert_ne!(layer_name(&saved), layer_name(&edited));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_termination_signal_applies_a_deferred_menu_edit_and_saves_it() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-exit-save-menu-signal");
    defer_layer_name_edit(&mut playback, &mut runner, &mut adapter);
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    let mut state = LoopState::new(HardwareRuntimeScheduler::new(
        Instant::now(),
        playback.last_snapshot_revision(),
    ));
    let (_midi_tx, midi_rx) = crate::runtime_handoff::channel();
    let (_input_tx, input_rx) = crate::runtime_handoff::channel();
    let (_encoder_tx, encoder_rx) = crate::runtime_handoff::channel();
    let inputs = LoopInputs {
        midi_rx: &midi_rx,
        input_rx: &input_rx,
        encoder_rx: &encoder_rx,
    };
    run_runtime_loop(
        &mut state,
        &mut playback,
        &mut runner,
        &mut adapter,
        &worker,
        &inputs,
        &mut InterruptedBoard,
    )
    .unwrap();
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);

    assert!(!runner.menu_work_pending());
    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, runner_patch(&runner));
    assert_ne!(layer_name(&saved), layer_name(&edited));
    worker.abort().unwrap();
    let _ = std::fs::remove_dir_all(root);
}
