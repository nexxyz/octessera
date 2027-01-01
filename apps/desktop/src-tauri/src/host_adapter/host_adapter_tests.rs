use super::{DesktopHostAudioState, DesktopPlaybackHostAdapter};
use crate::audio_prep_service::spawn_desktop_audio_control;
use crate::recording::DesktopRecording;
use playback_runtime::{RuntimePlatformEffect, RuntimePlatformRequest};
use rodio_engine_source::{event_queue, EngineEvent, EngineEventReceiver};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};

fn temp_store_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "octessera-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A store holding the factory System, so patches pass the System check every save runs.
fn factory_store_dir(name: &str) -> PathBuf {
    let dir = temp_store_dir(name);
    store_files::write_json_atomically(&dir.join("system.json"), &factory_documents().system)
        .unwrap();
    dir
}

fn factory_documents() -> playback_runtime::SystemPatchDocuments {
    playback_runtime::split_system_patch_documents(&playback_runtime::desktop_default_config())
        .unwrap()
}

/// The factory patch with a tempo of 100 + `take`, so a test tells its saves apart.
fn take(take: u32) -> serde_json::Value {
    let mut patch = factory_documents().patch;
    patch["runtimeConfig"]["transport"]["bpm"] = serde_json::json!(100 + take);
    patch
}

fn test_adapter() -> (DesktopPlaybackHostAdapter, EngineEventReceiver) {
    test_adapter_with_recording_dir(
        std::env::temp_dir().join(format!("octessera-recording-test-{}", std::process::id())),
    )
}

fn test_adapter_with_recording_dir(
    recording_dir: PathBuf,
) -> (DesktopPlaybackHostAdapter, EngineEventReceiver) {
    let (engine_tx, engine_rx) = event_queue();
    let (platform_service_tx, _) = mpsc::sync_channel(32);
    let (audio_control, _audio_prep_result_rx) = spawn_desktop_audio_control(engine_tx.clone());
    let adapter = DesktopPlaybackHostAdapter {
        audio: DesktopHostAudioState {
            engine_tx,
            audio_control,
            recording: DesktopRecording::new(recording_dir),
            output_request_tx: mpsc::channel().0,
        },
        midi_out: playback_runtime::TimedMidiSender::new("midi-test", || {}),
        midi_in: Arc::new(Mutex::new(None)),
        midi_in_handler: Arc::new(|_| {}),
        store_dir: PathBuf::new(),
        pending_default_save: playback_runtime::DeferredDefaultSave::default(),
        platform_service_tx,
        platform_jobs_admitted: std::cell::Cell::new(0),
        selected_midi_output_id: None,
        selected_midi_input_id: None,
        midi_output_missing: false,
        midi_input_missing: false,
        app_exit: None,
        momentary_fx_types: playback_runtime::MomentaryFxTypes::new(),
    };
    (adapter, engine_rx)
}

fn next_event(rx: &mut EngineEventReceiver) -> EngineEvent {
    let deadline = std::time::Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    loop {
        match rx.try_recv() {
            Ok(event) => return event,
            Err(_) => {
                assert!(std::time::Instant::now() < deadline, "audio event timeout");
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    }
}

fn platform_request(effect: RuntimePlatformEffect) -> RuntimePlatformRequest {
    RuntimePlatformRequest::new(effect, "test-request".into(), None)
}

mod audio;
mod drum;
mod failure_identity;
mod momentary;
mod platform;
mod preset_case;
mod recording;
mod sampler;
mod silence_fence;
mod startup_menu;
mod store;
mod store_load_admission;
mod store_split;

#[test]
fn a_plug_change_of_a_port_no_longer_picked_is_ignored() {
    let (mut adapter, _) = test_adapter();
    adapter.selected_midi_input_id = Some("name:Pads".into());

    assert!(adapter
        .midi_input_reconnected("name:Keys", Ok(true))
        .is_none());
}

/// The input watch opens the port again off the runtime's thread; the runtime only reports what
/// it found, here a port still unplugged, and touches no port itself.
#[test]
fn a_reconnect_the_input_watch_made_reports_its_status_without_opening_a_port() {
    let (mut adapter, _) = test_adapter();
    adapter.selected_midi_input_id = Some("name:Keys".into());

    let status = adapter.midi_input_reconnected("name:Keys", Ok(false));

    assert!(matches!(
        status,
        Some(playback_runtime::HostMessage::RuntimeResult {
            result: playback_runtime::RuntimeStoreResult::MidiStatus { ok: true, message: Some(ref message), answers_pick: false, .. }
        }) if message == "not connected"
    ));
    assert!(adapter.midi_in.lock().unwrap().is_none());
}

/// The output watch's listings reconnect the picked MIDI Out only when its device went or came
/// back, as on the boards.
#[test]
fn a_picked_midi_out_reconnects_when_its_device_goes_or_comes_back() {
    let (mut adapter, _) = test_adapter();
    let synth = "name:Octessera test synth that is never plugged in".to_string();
    assert!(adapter
        .midi_outputs_listed(std::slice::from_ref(&synth))
        .is_none());

    adapter.selected_midi_output_id = Some(synth.clone());
    assert!(adapter
        .midi_outputs_listed(std::slice::from_ref(&synth))
        .is_none());

    let status = adapter.midi_outputs_listed(&[]);
    assert!(matches!(
        status,
        Some(playback_runtime::HostMessage::RuntimeResult {
            result: playback_runtime::RuntimeStoreResult::MidiStatus { ok: true, message: Some(ref message), answers_pick: false, .. }
        }) if message == "not connected"
    ));
    assert!(adapter.midi_output_missing);
    assert!(adapter.midi_outputs_listed(&[]).is_none());
}
