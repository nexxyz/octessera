use super::*;
use crate::render::HardwareRenderTargets;
use crate::runtime_dispatch::{dispatch_runtime_message, process_runtime_output};
use playback_runtime::{NativeRunnerConfig, RuntimeConfig};
use serde_json::{json, Value};
use std::sync::Arc;

struct InterruptedBoard;

impl BoardLoop for InterruptedBoard {
    fn service_audio(
        &mut self,
        _playback: &mut PlaybackRuntime,
        _runner: &mut NativeRunner,
        _adapter: &mut PiHostAdapter,
    ) -> Result<(), String> {
        Ok(())
    }

    fn handle_power_request(
        &mut self,
        _playback: &PlaybackRuntime,
        _runner: &mut NativeRunner,
        _adapter: &mut PiHostAdapter,
        _render_worker: &RenderWorker,
    ) -> bool {
        false
    }

    fn interrupted(&self) -> bool {
        true
    }
}

struct EditedStore {
    root: std::path::PathBuf,
    default_path: std::path::PathBuf,
    edited: Value,
    playback: PlaybackRuntime,
    runner: NativeRunner,
    adapter: PiHostAdapter,
}

/// A runner with one coalesced autosave pending and no `default.patch.json` on disk yet.
fn edited_store(name: &str) -> EditedStore {
    let root = crate::test_temp_dir::unique_temp_path(name);
    let mut full_default: Value =
        serde_json::from_str(include_str!("../../../../config/generated/pi/default.json")).unwrap();
    full_default["runtimeConfig"]["autoSaveDefault"] = json!(true);
    full_default["runtimeConfig"]["rollingBackups"] = json!(false);
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        audio_optimization_capacity_available: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.apply_config_payload(full_default.clone()).unwrap();
    runner.skip_startup_splash();
    runner
        .test_focus_menu_item("aux:0:turn.instruments.0.synth.osc1.levelPct")
        .unwrap();
    runner
        .send_music_first(HostMessage::DeviceInput {
            input: json!({"type":"encoder_press","id":"main"}),
            request_snapshot: Some(false),
        })
        .unwrap();
    let store = root.join("store");
    crate::pi_store_test_support::write_pair(&store, &full_default);
    let default_path = store.join("default.patch.json");
    std::fs::remove_file(&default_path).unwrap();
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut adapter = PiHostAdapter::new(
        None,
        store,
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        playback_runtime::AudioOutputSet::jack(),
    );
    let output = playback
        .dispatch_runner_messages(
            runner.messages_with_snapshot().unwrap(),
            &mut runner,
            &mut adapter,
        )
        .unwrap();
    process_runtime_output(&mut playback, &mut runner, &mut adapter, output).unwrap();
    dispatch_runtime_message(
        &mut playback,
        &mut runner,
        &mut adapter,
        HostMessage::DeviceInput {
            input: json!({"type":"encoder_turn","id":"aux1","delta":-1}),
            request_snapshot: Some(false),
        },
    )
    .unwrap();
    let edited = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();
    assert!(!default_path.exists());
    EditedStore {
        root,
        default_path,
        edited,
        playback,
        runner,
        adapter,
    }
}

#[test]
fn a_termination_signal_writes_the_coalesced_autosave_before_the_loop_ends() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-exit-save");

    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    let mut state = LoopState::new(
        HardwareRuntimeScheduler::new(Instant::now(), playback.last_snapshot_revision()),
        None,
    );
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

    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, edited);
    worker.abort().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_exit_save_is_still_written_when_the_first_store_barrier_times_out() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-exit-save-busy");
    let release_tx = hold_store_worker(&adapter);

    save_for_exit_releasing_after(&mut playback, &mut runner, &mut adapter, release_tx, 2);

    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, edited);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn the_exit_save_writes_the_last_edit_behind_a_stuck_default_write() {
    let EditedStore {
        root,
        default_path,
        mut playback,
        mut runner,
        mut adapter,
        ..
    } = edited_store("octessera-exit-save-behind-default");
    let release_tx = hold_store_worker(&adapter);
    runner.make_deferred_work_due_now();
    assert!(adapter
        .flush_native_persistence_at(&mut playback, &mut runner, Instant::now(), true)
        .is_empty());
    assert!(adapter
        .core
        .platform_service
        .native_default_write()
        .is_some());
    dispatch_runtime_message(
        &mut playback,
        &mut runner,
        &mut adapter,
        HostMessage::DeviceInput {
            input: json!({"type":"encoder_turn","id":"aux1","delta":-1}),
            request_snapshot: Some(false),
        },
    )
    .unwrap();
    let last_edit = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();

    save_for_exit_releasing_after(&mut playback, &mut runner, &mut adapter, release_tx, 3);

    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, last_edit);
    let _ = std::fs::remove_dir_all(root);
}

/// A System save the worker finished but the loop has not read back yet still counts as a
/// pending write in the runner; the exit reads it back first, so the patch edit is still saved.
#[test]
fn the_exit_save_writes_the_last_edit_behind_a_finished_system_save() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-exit-save-behind-system");
    put_back_the_factory_store(&default_path);
    runner.test_focus_menu_item("sound.optimizeFor").unwrap();
    for input in [
        json!({"type":"encoder_press","id":"main"}),
        json!({"type":"encoder_turn","id":"main","delta":1}),
        json!({"type":"encoder_press","id":"main"}),
        json!({"type":"encoder_turn","id":"main","delta":1}),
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
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);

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
    let full_default: Value =
        serde_json::from_str(include_str!("../../../../config/generated/pi/default.json")).unwrap();
    crate::pi_store_test_support::write_pair(default_path.parent().unwrap(), &full_default);
}

/// Parks the store worker in a gate job until the returned sender releases it.
fn hold_store_worker(adapter: &PiHostAdapter) -> mpsc::Sender<()> {
    let (entered_tx, entered_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::channel();
    adapter
        .core
        .platform_service
        .enqueue(crate::platform_service::PlatformJob::new(
            playback_runtime::RuntimePlatformRequest::new(
                playback_runtime::RuntimePlatformEffect::SystemInfoRequest,
                "busy-store".into(),
                None,
            ),
            crate::platform_service::PlatformJobKind::TestGate {
                entered: entered_tx,
                release: release_rx,
            },
        ))
        .unwrap();
    entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    release_tx
}

/// Runs the exit save with a 1 s barrier and opens the gate once `queued` jobs wait behind it.
/// A job behind the first barrier is only queued once that barrier has timed out. The niced
/// worker can take longer than the second barrier's 1 s to write the save on a loaded machine,
/// so this waits for it to finish what the exit queued.
fn save_for_exit_releasing_after(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    release_tx: mpsc::Sender<()>,
    queued: usize,
) {
    let barrier_timeout = Duration::from_secs(1);
    let queued_jobs = adapter.core.platform_service.queued_jobs_probe();
    let releaser = std::thread::spawn(move || {
        let give_up = Instant::now() + 10 * barrier_timeout;
        while queued_jobs() < queued && Instant::now() < give_up {
            std::thread::sleep(Duration::from_millis(5));
        }
        release_tx.send(()).unwrap();
    });
    crate::host_power_lifecycle::save_pending_persistence_for_exit_within(
        playback,
        runner,
        adapter,
        barrier_timeout,
    );
    releaser.join().unwrap();
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);
}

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

    crate::host_power_lifecycle::save_pending_persistence_for_exit_within(
        &mut playback,
        &mut runner,
        &mut adapter,
        Duration::from_secs(1),
    );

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
    adapter.test_set_power_request(crate::host_adapter::PowerRequest::Shutdown);
    assert!(adapter.shutdown_pending());

    crate::host_power_lifecycle::save_pending_persistence_for_exit_within(
        &mut playback,
        &mut runner,
        &mut adapter,
        Duration::from_secs(1),
    );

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
    let worker = RenderWorker::spawn(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    let mut state = LoopState::new(
        HardwareRuntimeScheduler::new(Instant::now(), playback.last_snapshot_revision()),
        None,
    );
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

    assert!(!runner.menu_work_pending());
    let saved: Value = serde_json::from_slice(&std::fs::read(&default_path).unwrap()).unwrap();
    assert_eq!(saved, runner_patch(&runner));
    assert_ne!(layer_name(&saved), layer_name(&edited));
    worker.abort().unwrap();
    let _ = std::fs::remove_dir_all(root);
}
