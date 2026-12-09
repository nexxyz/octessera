//! The worker's own loop, run on a thread over a store in a temp folder: it shows the first
//! frame, turns a held Arp key while the transport is stopped, and writes its save on exit.

use super::super::{desktop_native_runner_config, RuntimeEmitter, RuntimeWorker, WorkerCommand};
use crate::audio_prep_service::spawn_desktop_audio_control;
use crate::desktop_platform_service::spawn_desktop_platform_service;
use crate::host_adapter::{DesktopHostAudioState, DesktopPlaybackHostAdapter};
use crate::recording::DesktopRecording;
use crate::types::RuntimeMessagesPayload;
use playback_runtime::scenario::{grid, ScenarioBuilder, SetupStep};
use playback_runtime::HostMessage;
use rodio_engine_source::{event_queue, EngineEvent, EngineEventReceiver};
use serde_json::Value;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct ChannelEmitter(Sender<RuntimeMessagesPayload>);

impl RuntimeEmitter for ChannelEmitter {
    fn emit_runtime_messages(&self, payload: RuntimeMessagesPayload) -> Result<(), String> {
        let _ = self.0.send(payload);
        Ok(())
    }

    fn exit_app(&self) {}
}

/// The shipped patch with L1 on Keys and its Arp on Up, and Auto Save on.
fn arp_keys_patch() -> Value {
    let mut patch = ScenarioBuilder::from_payload(
        desktop_native_runner_config(),
        playback_runtime::desktop_default_config(),
    )
    .unwrap();
    patch.open(&["Build", "L1:", "Beh.", "[Human]", "keys"]);
    patch.open(&["Link", "L1:", "Arp"]);
    patch.set_value("Mode", "layers.0.link.arp.mode", "up");
    let mut config = patch.runner().test_config_payload();
    config["runtimeConfig"]["autoSaveDefault"] = true.into();
    config
}

fn write_store(store: &Path, config: &Value) {
    let documents = playback_runtime::split_system_patch_documents(config).unwrap();
    std::fs::create_dir_all(store).unwrap();
    for (file, document) in [
        ("system.json", &documents.system),
        ("default.patch.json", &documents.patch),
    ] {
        std::fs::write(store.join(file), serde_json::to_vec(document).unwrap()).unwrap();
    }
}

/// The device inputs that turn L1's Arp Mode from Up to Down from the root menu.
fn arp_down_inputs(config: Value) -> Vec<Value> {
    let mut edit = ScenarioBuilder::from_payload(desktop_native_runner_config(), config).unwrap();
    edit.open(&["Link", "L1:", "Arp"]);
    edit.set_value("Mode", "layers.0.link.arp.mode", "down");
    edit.build()
        .setup
        .into_iter()
        .filter_map(|step| match step {
            SetupStep::Input(input) => Some(input),
            SetupStep::Checkpoint { .. } => None,
        })
        .collect()
}

/// How late a stopped Arp turn may reach the engine: the worker wakes at the turn, so only
/// thread scheduling delays it, where the 100 ms UI refresh alone would leave some turns 75 ms
/// late or more.
const TURN_LATENESS: Duration = Duration::from_millis(50);

/// The first `count` note-ons the engine receives, with when they arrived.
fn held_key_turns(engine: &mut EngineEventReceiver, count: usize) -> Vec<(Instant, u8)> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut turns = Vec::new();
    while turns.len() < count && Instant::now() < deadline {
        match engine.try_recv() {
            Ok(EngineEvent::NoteOn { note, .. }) => turns.push((Instant::now(), note)),
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
    assert_eq!(turns.len(), count, "the held key turned only {turns:?}");
    turns
}

/// Waits for the first snapshot the worker emits that `wanted` accepts.
fn next_snapshot(
    payloads: &Receiver<RuntimeMessagesPayload>,
    wanted: impl Fn(&Value) -> bool,
) -> Value {
    loop {
        let payload = payloads
            .recv_timeout(Duration::from_secs(10))
            .expect("the worker emitted no wanted snapshot");
        if let Some(snapshot) = payload
            .messages
            .into_iter()
            .filter(|message| message["type"] == "snapshot")
            .map(|message| message["snapshot"].clone())
            .find(|snapshot| wanted(snapshot))
        {
            return snapshot;
        }
    }
}

fn device_input(input: Value) -> WorkerCommand {
    WorkerCommand::Dispatch(
        HostMessage::DeviceInput {
            input,
            request_snapshot: Some(true),
        },
        mpsc::channel().0,
    )
}

#[test]
fn the_worker_loop_shows_a_frame_turns_a_stopped_arp_and_saves_on_exit() {
    let root = std::env::temp_dir().join(format!(
        "octessera-worker-loop-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let store = root.join("store");
    let config = arp_keys_patch();
    write_store(&store, &config);
    let (engine_tx, mut engine_rx) = event_queue();
    let (audio_control, audio_prep_result_rx) = spawn_desktop_audio_control(engine_tx.clone());
    let platform_service = spawn_desktop_platform_service();
    let adapter = DesktopPlaybackHostAdapter::new(
        DesktopHostAudioState {
            engine_tx,
            audio_control,
            recording: DesktopRecording::with_screen_directory(
                root.join("recordings"),
                root.join("screen-recordings"),
            ),
            output_reopen_tx: mpsc::channel().0,
        },
        Arc::new(Mutex::new(None)),
        Arc::new(|_| {}),
        store.clone(),
        platform_service.request_tx,
    );
    let (payload_tx, payload_rx) = mpsc::channel();
    let (_audio_failure_tx, audio_failure_rx) = mpsc::channel();
    let (_output_back_tx, output_back_rx) = mpsc::channel();
    let (command_tx, command_rx) = mpsc::channel();
    let platform_service_result_rx = platform_service.result_rx;
    let worker = std::thread::spawn(move || {
        RuntimeWorker::new(
            Arc::new(ChannelEmitter(payload_tx)),
            audio_failure_rx,
            output_back_rx,
            audio_prep_result_rx,
            adapter,
            platform_service_result_rx,
        )
        .run(command_rx);
    });

    let first_frame = next_snapshot(&payload_rx, |_| true);
    assert!(first_frame["display"].is_object(), "{first_frame}");
    next_snapshot(&payload_rx, |snapshot| {
        snapshot["activeBehavior"] == "keys" && snapshot["display"]["splash"] == ""
    });

    command_tx.send(device_input(grid(3, 3, true))).unwrap();
    let turns = held_key_turns(&mut engine_rx, 5);
    let sixteenth = Duration::from_secs_f64(
        15.0 / config["runtimeConfig"]["transport"]["bpm"]
            .as_f64()
            .unwrap(),
    );
    let (first, _) = turns[0];
    for (turn, (at, note)) in turns.iter().enumerate() {
        assert_eq!(*note, turns[0].1, "the held key alone turns");
        let due = first + sixteenth * turn as u32;
        assert!(
            at.saturating_duration_since(due) <= TURN_LATENESS,
            "turn {turn} came {:?} after its sixteenth",
            at.duration_since(due)
        );
    }

    for input in arp_down_inputs(config) {
        command_tx.send(device_input(input)).unwrap();
    }
    drop(command_tx);
    worker.join().unwrap();

    let saved: Value =
        serde_json::from_slice(&std::fs::read(store.join("default.patch.json")).unwrap()).unwrap();
    assert_eq!(
        saved["runtimeConfig"]["layers"][0]["link"]["arp"]["mode"],
        "down"
    );
    let _ = std::fs::remove_dir_all(root);
}
