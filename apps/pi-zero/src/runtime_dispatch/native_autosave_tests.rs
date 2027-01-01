use super::*;
use playback_runtime::{NativeRunnerConfig, RuntimeConfig, RuntimeTransportState};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fixture() -> (PlaybackRuntime, NativeRunner, PiHostAdapter, PathBuf) {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-playing-legacy-autosave");
    let mut full_default: Value = playback_runtime::pi_default_config();
    full_default["runtimeConfig"]["autoSaveDefault"] = json!(true);
    full_default["runtimeConfig"]["rollingBackups"] = json!(false);
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        host_saves_patches: true,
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
    std::fs::remove_file(store.join("default.patch.json")).unwrap();
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut adapter = PiHostAdapter::new(
        None,
        store,
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        playback_runtime::AudioOutputSet::jack(),
    );
    let initial = runner.messages_with_snapshot().unwrap();
    let output = playback
        .dispatch_runner_messages(initial, &mut runner, &mut adapter)
        .unwrap();
    process_runtime_output(&mut playback, &mut runner, &mut adapter, output).unwrap();
    (playback, runner, adapter, root)
}

fn input(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    input: Value,
) {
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

fn read_default(path: &std::path::Path) -> Option<Value> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

/// The patch without its layers' worlds, which take their first step at Play.
fn without_worlds(mut value: Value) -> Value {
    match &mut value {
        Value::Object(object) => {
            object.remove("savedState");
            object.values_mut().for_each(|child| {
                *child = without_worlds(child.take());
            });
        }
        Value::Array(items) => items.iter_mut().for_each(|child| {
            *child = without_worlds(child.take());
        }),
        _ => {}
    }
    value
}

/// Submits the due autosave and waits for the store worker to finish it. The worker runs at nice 10
/// on Linux, so on a loaded machine its validate and write can take seconds; the barrier only
/// guards against a hang.
fn save_due_default(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    path: &std::path::Path,
    expected: &Value,
    due_at: Instant,
) {
    assert!(adapter
        .flush_native_persistence_at(playback, runner, due_at, false)
        .is_empty());
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);
    handle_deferred_host_work(playback, runner, adapter).unwrap();
    assert_eq!(read_default(path), Some(expected.clone()));
}

#[test]
fn stopped_edit_survives_play_transition_and_native_save_completes() {
    let (mut playback, mut runner, mut adapter, root) = fixture();
    assert_eq!(
        playback.last_status().unwrap().transport,
        RuntimeTransportState::Stopped
    );
    input(
        &mut playback,
        &mut runner,
        &mut adapter,
        json!({"type":"encoder_turn","id":"aux1","delta":-1}),
    );
    std::thread::sleep(Duration::from_millis(160));
    let observed_from = Instant::now();
    handle_deferred_host_work(&mut playback, &mut runner, &mut adapter).unwrap();
    let observed_by = Instant::now();
    let stopped_edit_payload = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();
    assert!(adapter
        .core
        .platform_service
        .native_default_write()
        .is_none());

    input(
        &mut playback,
        &mut runner,
        &mut adapter,
        json!({"type":"button_s","pressed":true}),
    );
    input(
        &mut playback,
        &mut runner,
        &mut adapter,
        json!({"type":"button_s","pressed":false}),
    );
    assert_eq!(
        playback.last_status().unwrap().transport,
        RuntimeTransportState::Playing
    );
    let too_early = observed_from + Duration::from_millis(1_999);
    assert!(adapter
        .flush_native_persistence_at(&mut playback, &mut runner, too_early, false)
        .is_empty());
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);
    let default_path = root.join("store/default.patch.json");
    assert!(!default_path.exists());

    let playing_payload = runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap();
    save_due_default(
        &mut playback,
        &mut runner,
        &mut adapter,
        &default_path,
        &playing_payload,
        observed_by + Duration::from_secs(2),
    );
    assert_eq!(
        without_worlds(read_default(&default_path).unwrap()),
        without_worlds(stopped_edit_payload),
        "Play must not revert the edit made while stopped"
    );

    let _ = std::fs::remove_dir_all(root);
}
