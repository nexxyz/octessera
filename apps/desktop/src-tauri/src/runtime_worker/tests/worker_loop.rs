//! The worker's own loop, run on a thread over a store in a temp folder: it shows the first
//! frame, turns a held Arp key while the transport is stopped, and writes its save on exit. When
//! the turns land is `advance_clock`'s `a_stopped_worker_ticks_the_runner_at_the_arp_turn`.

use super::super::{desktop_native_runner_config, RuntimeWorker, WorkerCommand};
use super::ChannelEmitter;
use crate::audio_prep_service::spawn_desktop_audio_control;
use crate::desktop_platform_service::spawn_desktop_platform_service;
use crate::host_adapter::{DesktopHostAudioState, DesktopPlaybackHostAdapter};
use crate::recording::DesktopRecording;
use crate::test_hang_guard::TEST_HANG_GUARD;
use playback_runtime::scenario::{button, grid, ScenarioBuilder, SetupStep};
use playback_runtime::{HostMessage, SyncSource};
use rodio_engine_source::{event_queue, EngineEvent, EngineEventReceiver};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The shipped patch with L1 on Keys and its Arp on Up, and Auto Save on.
pub(super) fn arp_keys_patch() -> Value {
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

/// The first `count` note-ons the engine receives.
fn sounding_notes(engine: &mut EngineEventReceiver, count: usize) -> Vec<u8> {
    let deadline = Instant::now() + TEST_HANG_GUARD;
    let mut turns = Vec::new();
    while turns.len() < count && Instant::now() < deadline {
        match engine.try_recv() {
            Ok(EngineEvent::NoteOn { note, .. }) => turns.push(note),
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
    assert_eq!(turns.len(), count, "only {turns:?} sounded");
    turns
}

/// Waits for the first snapshot the worker emits that `wanted` accepts.
fn next_snapshot(batches: &Receiver<Vec<Value>>, wanted: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + TEST_HANG_GUARD;
    loop {
        let messages = batches
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("the worker emitted no wanted snapshot");
        if let Some(snapshot) = messages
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

struct RunningWorker {
    root: PathBuf,
    commands: Sender<WorkerCommand>,
    batches: Receiver<Vec<Value>>,
    engine: EngineEventReceiver,
    thread: JoinHandle<()>,
}

impl RunningWorker {
    /// Starts the worker over a store that holds `config`.
    fn start(config: &Value) -> Self {
        Self::start_prepared(config, |_| {})
    }

    /// [`Self::start`] with the splash skipped and toasts that never expire.
    fn start_with_display_held(config: &Value) -> Self {
        Self::start_prepared(config, |worker| {
            worker.runner.skip_startup_splash();
            worker.runner.test_set_display_time(Instant::now());
        })
    }

    fn start_prepared(config: &Value, prepare: fn(&mut RuntimeWorker)) -> Self {
        let root = std::env::temp_dir().join(format!(
            "octessera-worker-loop-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = root.join("store");
        write_store(&store, config);
        let (engine_tx, engine) = event_queue();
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
                output_request_tx: mpsc::channel().0,
            },
            Arc::new(Mutex::new(None)),
            Arc::new(|_| {}),
            store,
            platform_service.request_tx,
        );
        let (batch_tx, batches) = mpsc::channel();
        let (_audio_failure_tx, audio_failure_rx) = mpsc::channel();
        let (_output_report_tx, output_report_rx) = mpsc::channel();
        let (commands, command_rx) = mpsc::channel();
        let platform_service_result_rx = platform_service.result_rx;
        let thread = std::thread::spawn(move || {
            let mut worker = RuntimeWorker::new(
                Arc::new(ChannelEmitter(batch_tx)),
                audio_failure_rx,
                output_report_rx,
                audio_prep_result_rx,
                adapter,
                platform_service_result_rx,
            );
            prepare(&mut worker);
            worker.run(command_rx);
        });
        Self {
            root,
            commands,
            batches,
            engine,
            thread,
        }
    }

    /// Closes the worker's commands, as quitting does, and reads the patch it left in the store.
    fn quit(self) -> Value {
        drop(self.commands);
        self.thread.join().unwrap();
        let path = self.root.join("store").join("default.patch.json");
        let saved = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let _ = std::fs::remove_dir_all(self.root);
        saved
    }
}

#[test]
fn the_worker_loop_shows_a_frame_turns_a_stopped_arp_and_saves_on_exit() {
    let config = arp_keys_patch();
    let mut worker = RunningWorker::start(&config);

    let first_frame = next_snapshot(&worker.batches, |_| true);
    assert!(first_frame["display"].is_object(), "{first_frame}");
    next_snapshot(&worker.batches, |snapshot| {
        snapshot["activeBehavior"] == "keys" && snapshot["display"]["splash"] == ""
    });

    worker
        .commands
        .send(device_input(grid(3, 3, true)))
        .unwrap();
    let turns = sounding_notes(&mut worker.engine, 5);
    assert!(turns.iter().all(|note| *note == turns[0]), "{turns:?}");

    for input in arp_down_inputs(config) {
        worker.commands.send(device_input(input)).unwrap();
    }

    let saved = worker.quit();
    assert_eq!(
        saved["runtimeConfig"]["layers"][0]["link"]["arp"]["mode"],
        "down"
    );
}

/// The UI hears a command's output on the worker's one event stream; the answer to its request
/// carries none.
#[test]
fn a_dispatch_sends_its_output_as_a_batch_and_the_ui_start_brings_the_frame_on_show() {
    let worker = RunningWorker::start(&playback_runtime::desktop_default_config());
    next_snapshot(&worker.batches, |snapshot| {
        snapshot["display"]["splash"] == ""
    });
    worker.batches.try_iter().for_each(drop);
    let (reply, replied) = mpsc::channel();
    worker
        .commands
        .send(WorkerCommand::Dispatch(
            HostMessage::TransportPulseStep {
                pulses: 0,
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot: Some(true),
            },
            reply,
        ))
        .unwrap();

    assert_eq!(replied.recv_timeout(TEST_HANG_GUARD), Ok(Ok(())));
    let batches: Vec<_> = worker.batches.try_iter().collect();
    let shown = batches.iter().any(|batch| {
        let position = |kind: &str| batch.iter().position(|message| message["type"] == kind);
        matches!((position("oled_frame"), position("snapshot")), (Some(frame), Some(snapshot))
            if frame < snapshot)
    });
    assert!(shown, "no batch brought the frame with its snapshot");
    worker.quit();
}

#[test]
fn quitting_right_after_a_tile_press_saves_the_press() {
    let mut patch = ScenarioBuilder::from_payload(
        desktop_native_runner_config(),
        playback_runtime::desktop_default_config(),
    )
    .unwrap();
    patch.open(&["Build", "L1:", "Beh.", "[Human]", "sequencer"]);
    let mut config = patch.runner().test_config_payload();
    config["runtimeConfig"]["autoSaveDefault"] = true.into();
    let tile = |patch: &Value| {
        let build = &patch["runtimeConfig"]["layers"][0]["build"];
        build["savedState"]["tiles"][3 * 8 + 3].clone()
    };
    let documents = playback_runtime::split_system_patch_documents(&config).unwrap();
    assert_eq!(tile(&documents.patch), false);
    let worker = RunningWorker::start(&config);
    next_snapshot(&worker.batches, |snapshot| {
        snapshot["activeBehavior"] == "sequencer" && snapshot["display"]["splash"] == ""
    });

    let press = device_input(grid(3, 3, true));
    worker.commands.send(press).unwrap();

    assert_eq!(tile(&worker.quit()), true);
}

/// As on the boards: the popup comes up, and nothing plays on under it while the app still runs.
#[test]
fn a_shutdown_with_a_take_that_cannot_finish_shows_the_popup_in_silence() {
    let config = playback_runtime::desktop_default_config();
    let mut worker = RunningWorker::start_with_display_held(&config);
    next_snapshot(&worker.batches, |snapshot| {
        snapshot["display"]["splash"] == ""
    });
    let mut menu = ScenarioBuilder::from_payload(desktop_native_runner_config(), config).unwrap();
    menu.open(&["Play", "Recording", "Rec Audio"]);
    menu.checkpoint("recording");
    menu.open(&["System", "Shutdown"]);
    menu.confirm();
    let mut steps = menu.build().setup.into_iter();
    let commands = worker.commands.clone();
    let mut send_until_checkpoint = || {
        for step in steps.by_ref() {
            let SetupStep::Input(input) = step else {
                return;
            };
            commands.send(device_input(input)).unwrap();
        }
    };
    let play = device_input(button("button_s", true));
    worker.commands.send(play).unwrap();
    send_until_checkpoint();
    next_snapshot(&worker.batches, |snapshot| {
        snapshot["display"]["toast"] == "Recording started"
    });
    let recordings = worker.root.join("recordings");
    let partial = std::fs::read_dir(&recordings).unwrap().next().unwrap();
    let name = partial.unwrap().file_name().into_string().unwrap();
    std::fs::create_dir(recordings.join(name.replace(".partial", ""))).unwrap();
    sounding_notes(&mut worker.engine, 3);

    send_until_checkpoint();

    let shown = next_snapshot(&worker.batches, |snapshot| {
        snapshot["runtimeError"].is_object()
    });
    let message = shown["runtimeError"]["message"].as_str().unwrap();
    assert!(
        message.starts_with("recording left unfinished: "),
        "{message}"
    );
    while worker.engine.try_recv().is_ok() {}
    for bytes in [vec![0xFA], vec![0xF8]] {
        let clock = WorkerCommand::NativeMidiRealtime(bytes, Instant::now());
        commands.send(clock).unwrap();
    }
    let (reply, answer) = mpsc::channel();
    let input = HostMessage::DeviceInput {
        input: grid(3, 3, true),
        request_snapshot: Some(true),
    };
    commands
        .send(WorkerCommand::Dispatch(input, reply))
        .unwrap();
    answer.recv_timeout(TEST_HANG_GUARD).unwrap().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    while let Ok(event) = worker.engine.try_recv() {
        assert!(!matches!(event, EngineEvent::NoteOn { .. }));
    }
    drop(commands);
    worker.quit();
}
