use crate::audio_output_player::OutputPlayer;
use crate::audio_output_watch::{OutputCheck, OUTPUT_CHECK_INTERVAL};
use crate::contained_audio_source::panic_message;
use crate::recording::{RecordingEngineSource, RecordingTapState};
use crate::types::{output_devices, AudioRuntime, SharedEngine};
use playback_runtime::{
    RuntimeAdapterError, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts, RuntimeOperation,
    RuntimePresentationMetrics, RuntimeStoreResult,
};
use realtime_engine::synth::DEFAULT_AUDIO_SAMPLE_RATE;
use rodio::Source;
use rodio_engine_source::{
    AudioLoadStatusReceiver, AudioLoadStatusSender, EngineEventReceiver, EngineSource,
};
use serde::Serialize;
use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};
use tauri::Emitter;

const MAX_CATCH_UP: Duration = Duration::from_millis(100);

#[derive(Clone, Serialize)]
struct AudioLoadPayload {
    ratio: f32,
    #[serde(rename = "workerUtilization")]
    worker_utilization: Option<f32>,
    #[serde(rename = "missedQuantumFlash")]
    missed_quantum_flash: bool,
    #[serde(rename = "blockRatioP95")]
    block_ratio_p95: f32,
    #[serde(rename = "blockRatioMax")]
    block_ratio_max: f32,
    blocks: u64,
    #[serde(rename = "controlEvents")]
    control_events: u64,
    #[serde(rename = "configEvents")]
    config_events: u64,
}

pub(crate) fn spawn_audio_engine_thread(
    control_rx: EngineEventReceiver,
    load_tx: AudioLoadStatusSender,
    failure_tx: Sender<RuntimeAdapterError>,
    output_link: OutputLink,
    no_audio: bool,
    recording_tap: RecordingTapState,
) {
    if no_audio {
        eprintln!("audio disabled (--no-audio)");
        thread::spawn(move || render_without_output(control_rx, load_tx, recording_tap));
        return;
    }

    thread::spawn(move || {
        use std::panic::{catch_unwind, AssertUnwindSafe};
        let result = catch_unwind(AssertUnwindSafe(|| {
            let engine = SharedEngine::new(control_rx, load_tx, recording_tap);
            run_output(&engine, &output_link, &failure_tx);
        }));
        if let Err(panic) = result {
            let msg = panic_message(panic.as_ref());
            eprintln!("audio thread panicked: {msg}");
            report_audio_failure(&failure_tx, format!("panic: {msg}"));
        }
    });
}

/// Plays the engine on this computer's outputs.
fn run_output(engine: &SharedEngine, link: &OutputLink, failure_tx: &Sender<RuntimeAdapterError>) {
    serve_output(
        link,
        output_devices,
        |device| AudioRuntime::open(device, engine, failure_tx.clone()),
        || engine.pulls.load(Ordering::Relaxed),
        |error| {
            eprintln!("audio error: {error}");
            report_audio_failure(failure_tx, error);
        },
    );
}

/// Plays on the output picked in `Audio Out`, or the default one, and serves the runtime worker's
/// requests. An output that fails to open or stops pulling is reported once; a lost pick moves to
/// the default at once, and a lost default waits for the next reopen request (a Play or Start),
/// which also looks for a missing pick again. The outputs are listed at most once per request, as
/// that can take half a second.
fn serve_output<D, T, S: FnOnce() -> T>(
    link: &OutputLink,
    list: impl Fn() -> Vec<(String, D)>,
    open_device: impl Fn(Option<&D>) -> Result<S, String>,
    pulls: impl Fn() -> u64,
    fail: impl Fn(String),
) {
    let mut player = OutputPlayer::new(load_pick(&link.pick_path));
    let mut waiting = Some(OutputRequest::Reopen);
    loop {
        let request = match waiting.take() {
            Some(request) => Ok(request),
            None => link.request_rx.recv_timeout(OUTPUT_CHECK_INTERVAL),
        };
        let listed = OnceCell::new();
        let outputs = || listed.get_or_init(&list).as_slice();
        let open = |name: Option<&str>| match name {
            None => open_device(None),
            Some(name) => match outputs().iter().find(|(listed, _)| listed == name) {
                Some((_, device)) => open_device(Some(device)),
                None => Err(format!("{name} is not connected")),
            },
        };
        match request {
            Ok(OutputRequest::Reopen) => {
                let before = player.playing().map(str::to_owned);
                match player.play_picked(open) {
                    Ok(replaced_lost) => link.report_plays_again(replaced_lost),
                    Err(error) => fail(error),
                }
                if player.playing() != before.as_deref() || player.playing() != player.picked() {
                    link.report_status(&player, outputs(), None);
                }
            }
            Ok(OutputRequest::List) => link.report_status(&player, outputs(), None),
            Ok(OutputRequest::Pick(first)) => {
                let device = link.last_pick(first, &mut waiting);
                let label = device.clone().unwrap_or_else(|| "System Default".into());
                let message = match player.pick(device, open) {
                    Ok(replaced_lost) => {
                        link.report_plays_again(replaced_lost);
                        save_pick(&link.pick_path, player.picked());
                        format!("Audio Out: {label}")
                    }
                    Err(error) => {
                        eprintln!("audio output {label}: {error}");
                        "Audio Out failed".into()
                    }
                };
                link.report_status(&player, outputs(), Some(message));
            }
            Ok(OutputRequest::ForgetPick) => {
                player.forget_pick();
                save_pick(&link.pick_path, None);
                match player.play_picked(open) {
                    Ok(replaced_lost) => link.report_plays_again(replaced_lost),
                    Err(error) if player.playing().is_none() => fail(error),
                    Err(_) => {}
                }
                link.report_status(&player, outputs(), None);
            }
            Err(RecvTimeoutError::Timeout) => match player.check(pulls()) {
                OutputCheck::Stalled => {
                    eprintln!("audio output stopped pulling");
                    let lost_pick = player.playing().is_some();
                    let moved = lost_pick && player.switch_to(None, open).is_ok();
                    if lost_pick {
                        let message = moved.then(|| "Audio Out lost".into());
                        link.report_status(&player, outputs(), message);
                    }
                    if !moved {
                        fail("Audio output stopped. Press Play to reopen it.".into());
                    }
                }
                OutputCheck::Resumed => link.report_plays_again(true),
                OutputCheck::Unchanged => {}
            },
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// What the runtime worker asks of the audio thread.
#[derive(Debug, PartialEq)]
pub(crate) enum OutputRequest {
    Reopen,
    List,
    Pick(Option<String>),
    ForgetPick,
}

/// What the audio thread tells the runtime worker.
pub(crate) enum OutputReport {
    /// A lost output plays again.
    PlaysAgain,
    Status(RuntimeStoreResult),
}

/// The audio thread's ends of its channels with the runtime worker, and the file that keeps the
/// picked output on this computer.
pub(crate) struct OutputLink {
    pub(crate) request_rx: Receiver<OutputRequest>,
    pub(crate) report_tx: Sender<OutputReport>,
    pub(crate) pick_path: PathBuf,
}

impl OutputLink {
    fn report_plays_again(&self, replaced_lost: bool) {
        if replaced_lost {
            let _ = self.report_tx.send(OutputReport::PlaysAgain);
        }
    }

    /// The last of the picks queued behind `first`, so quick clicks open only the output clicked
    /// last; a request of another kind that ends them is left in `waiting`.
    fn last_pick(
        &self,
        first: Option<String>,
        waiting: &mut Option<OutputRequest>,
    ) -> Option<String> {
        let mut device = first;
        while let Ok(request) = self.request_rx.try_recv() {
            match request {
                OutputRequest::Pick(later) => device = later,
                other => {
                    *waiting = Some(other);
                    break;
                }
            }
        }
        device
    }

    /// The output that plays is listed even when the computer leaves it out, as it can while the
    /// output is busy.
    fn report_status<T, D>(
        &self,
        player: &OutputPlayer<T>,
        listed: &[(String, D)],
        message: Option<String>,
    ) {
        let mut outputs: Vec<String> = listed.iter().map(|(name, _)| name.clone()).collect();
        outputs.extend(
            player
                .playing()
                .filter(|playing| listed.iter().all(|(name, _)| name != playing))
                .map(str::to_owned),
        );
        let status = RuntimeStoreResult::AudioOutputStatus {
            outputs,
            picked: player.picked().map(str::to_owned),
            playing: player.playing().map(str::to_owned),
            message,
        };
        let _ = self.report_tx.send(OutputReport::Status(status));
    }
}

/// The file in the desktop store that keeps the picked output.
pub(crate) const PICK_FILE: &str = "audio-output.json";

fn load_pick(path: &Path) -> Option<String> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()?
}

pub(crate) fn save_pick(path: &Path, picked: Option<&str>) {
    if let Err(error) = store_files::write_json_atomically(path, &serde_json::json!(picked)) {
        eprintln!("saving the audio output failed: {error}");
    }
}

fn report_audio_failure(failure_tx: &Sender<RuntimeAdapterError>, message: String) {
    let _ = failure_tx.send(RuntimeAdapterError::from_facts(RuntimeErrorFacts::new(
        RuntimeErrorDomain::Audio,
        RuntimeErrorCode::AudioThreadFailed,
        RuntimeOperation::AudioThread,
        Some(message),
    )));
}

/// Pulls the engine at its real-time pace and drops the audio, so the runtime, recordings and
/// load reports behave as with a sound card.
fn render_without_output(
    control_rx: EngineEventReceiver,
    load_tx: AudioLoadStatusSender,
    recording_tap: RecordingTapState,
) {
    let engine = EngineSource::with_load_status_tx(
        control_rx,
        DEFAULT_AUDIO_SAMPLE_RATE,
        Some(load_tx),
        crate::runtime_worker::DESKTOP_AUTO_START_LOADS,
    );
    let block_frames = engine.block_frames();
    let block_samples = block_frames * usize::from(engine.channels());
    let block_time =
        Duration::from_secs_f64(block_frames as f64 / DEFAULT_AUDIO_SAMPLE_RATE as f64);
    let mut source = RecordingEngineSource::new(engine, recording_tap);
    let mut next_block_at = Instant::now();
    loop {
        if source.by_ref().take(block_samples).count() < block_samples {
            return;
        }
        let now = Instant::now();
        next_block_at = next_block_deadline(next_block_at, block_time, now);
        thread::sleep(next_block_at.saturating_duration_since(now));
    }
}

/// The next block's deadline; after a stall of more than [`MAX_CATCH_UP`] it starts again from
/// `now` instead of rendering the backlog back to back.
fn next_block_deadline(previous: Instant, block_time: Duration, now: Instant) -> Instant {
    let next = previous + block_time;
    if now.saturating_duration_since(next) > MAX_CATCH_UP {
        now
    } else {
        next
    }
}

pub(crate) fn spawn_load_listener(
    load_rx: AudioLoadStatusReceiver,
    app_handle: tauri::AppHandle,
    worker_tx: std::sync::mpsc::Sender<crate::runtime_worker::WorkerCommand>,
) {
    thread::spawn(move || {
        while let Ok(status) = load_rx.recv() {
            let _ = worker_tx.send(crate::runtime_worker::WorkerCommand::PresentationMetrics(
                RuntimePresentationMetrics {
                    audio_load_ratio: status.ratio,
                    worker_utilization: status.worker_utilization,
                    missed_quantum_flash: status.missed_quantum_flash,
                    output_clipped: status.output_clipped,
                    audio_misses: status.audio_misses,
                },
            ));
            let _ = app_handle.emit(
                "audio_load",
                AudioLoadPayload {
                    ratio: status.ratio,
                    worker_utilization: status.worker_utilization,
                    missed_quantum_flash: status.missed_quantum_flash,
                    block_ratio_p95: status.block_ratio_p95,
                    block_ratio_max: status.block_ratio_max,
                    blocks: status.blocks,
                    control_events: status.control_events,
                    config_events: status.config_events,
                },
            );
        }
    });
}

#[cfg(test)]
mod output_tests;
#[cfg(test)]
mod tests;
