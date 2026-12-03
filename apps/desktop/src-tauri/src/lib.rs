mod audio_config;
mod audio_output_watch;
mod audio_prep_service;
mod audio_thread;
mod commands;
mod contained_audio_source;
mod desktop_platform_service;
#[cfg(feature = "headless")]
pub mod headless;
mod host_adapter;
mod instance_handoff;
mod midi;
mod persistence;
mod recording;
mod runtime_worker;
mod samples;
mod startup_failure;
mod store_startup;
mod types;

use audio_prep_service::{
    spawn_desktop_audio_control, AudioGenerationState, DesktopAudioPrepState,
};
use audio_thread::{spawn_audio_engine_thread, spawn_load_listener};
use desktop_platform_service::spawn_desktop_platform_service;
use host_adapter::{DesktopHostAudioState, DesktopPlaybackHostAdapter};
use realtime_engine::synth::INSTRUMENT_SLOT_COUNT;
use rodio_engine_source::event_queue;
use rodio_engine_source::SampleDecodeCache;
use runtime_worker::{RuntimeWorker, WorkerCommand};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::Manager;

pub(crate) struct AppState {
    worker_tx: mpsc::Sender<crate::runtime_worker::WorkerCommand>,
    runtime_outbox: Arc<Mutex<Vec<crate::types::RuntimeMessagesPayload>>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let no_audio = std::env::args().any(|arg| arg == "--no-audio");

    let (engine_tx, engine_rx) = event_queue();
    let (load_tx, load_rx) = rodio_engine_source::audio_load_status_channel();
    let (audio_failure_tx, audio_failure_rx) =
        mpsc::channel::<playback_runtime::RuntimeAdapterError>();
    let synth_slots = Arc::new(Mutex::new([true; INSTRUMENT_SLOT_COUNT]));
    let sample_decode_cache = SampleDecodeCache::new();
    let sample_bank_signature = Arc::new(Mutex::new(String::new()));
    let generations = Arc::new(Mutex::new(AudioGenerationState::default()));
    let config_revision = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let midi_in = Arc::new(Mutex::new(None));
    let runtime_outbox = Arc::new(Mutex::new(Vec::new()));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let app_handle = app.handle().clone();
            let startup_result = samples::initialize_samples_root(app)
                .and_then(|()| {
                    store_startup::ensure_store_dir(app).map_err(|error| {
                        if matches!(
                            error,
                            store_startup::DesktopStoreStartupError::HandedOffToRunning
                        ) {
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.hide();
                            }
                            std::process::exit(0);
                        }
                        error.to_string()
                    })
                })
                .and_then(|store| {
                    recording::resolve_recordings_dir(app).and_then(|recording_dir| {
                        recording::resolve_screen_recordings_dir(app).map(|screen_recording_dir| {
                            (store, recording_dir, screen_recording_dir)
                        })
                    })
                });
            let ((store_dir, store_lock), recording_dir, screen_recording_dir) =
                match startup_failure::decide_startup(startup_result, |title, message| {
                    startup_failure::present_native_startup_error(app, title, message);
                }) {
                    startup_failure::StartupDecision::Continue(paths) => paths,
                    startup_failure::StartupDecision::FailurePresented => return Ok(()),
                };
            app.manage(store_lock);
            let window_handle = app_handle.clone();
            match instance_handoff::listen(&store_dir, move || {
                let Some(window) = window_handle.get_webview_window("main") else {
                    return false;
                };
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
                true
            }) {
                Ok(port) => {
                    app.manage(port);
                }
                Err(error) => eprintln!("second-instance hand-off unavailable: {error}"),
            }
            media_recording::spawn_partial_take_repair(
                [recording_dir.as_path(), screen_recording_dir.as_path()],
                || {},
            );
            let recording = recording::DesktopRecording::with_screen_directory(
                recording_dir,
                screen_recording_dir,
            );
            let (output_reopen_tx, output_reopen_rx) = mpsc::channel();
            let (output_back_tx, output_back_rx) = mpsc::channel();
            spawn_audio_engine_thread(
                engine_rx,
                load_tx,
                audio_failure_tx,
                output_reopen_rx,
                output_back_tx,
                no_audio,
                recording.tap_state(),
            );
            let platform_service = spawn_desktop_platform_service();
            let (audio_control, audio_prep_result_rx) = spawn_desktop_audio_control(
                engine_tx.clone(),
                DesktopAudioPrepState {
                    config_revision: config_revision.clone(),
                    synth_slots: synth_slots.clone(),
                    sample_decode_cache: sample_decode_cache.clone(),
                    sample_bank_signature: sample_bank_signature.clone(),
                    generations: generations.clone(),
                },
            );
            let (native_midi_tx, native_midi_rx) = mpsc::channel::<(Vec<u8>, Instant)>();
            let midi_in_handler: midi::MidiInputHandler = Arc::new(move |bytes| {
                let _ = native_midi_tx.send((bytes, Instant::now()));
            });
            let worker_tx = RuntimeWorker::spawn(
                app_handle.clone(),
                runtime_outbox.clone(),
                audio_failure_rx,
                output_back_rx,
                audio_prep_result_rx,
                DesktopPlaybackHostAdapter::new(
                    DesktopHostAudioState {
                        engine_tx: engine_tx.clone(),
                        audio_control,
                        recording: recording.clone(),
                        output_reopen_tx,
                    },
                    midi_in.clone(),
                    midi_in_handler.clone(),
                    store_dir.clone(),
                    platform_service.request_tx,
                ),
                platform_service.result_rx,
            );
            let plug_change_tx = worker_tx.clone();
            midi::spawn_input_watch(midi_in.clone(), midi_in_handler, move |id, connected| {
                let _ = plug_change_tx.send(WorkerCommand::MidiInputReconnected(id, connected));
            });
            let midi_worker_tx = worker_tx.clone();
            std::thread::spawn(move || {
                while let Ok((bytes, received_at)) = native_midi_rx.recv() {
                    let command =
                        if let Some(change) = playback_runtime::MidiControlChange::parse(&bytes) {
                            WorkerCommand::NativeMidiControlChange(change)
                        } else if let Some(note) = playback_runtime::MidiNote::parse(&bytes) {
                            WorkerCommand::NativeMidiNote(note)
                        } else {
                            WorkerCommand::NativeMidiRealtime(bytes, received_at)
                        };
                    if midi_worker_tx.send(command).is_err() {
                        break;
                    }
                }
            });
            spawn_load_listener(load_rx, app_handle, worker_tx.clone());
            app.manage(AppState {
                worker_tx,
                runtime_outbox,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::runtime_dispatch,
            commands::runtime_drain_messages
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                if let Some(state) = app.try_state::<AppState>() {
                    if !runtime_worker::request_worker_exit_preparation(
                        &state.worker_tx,
                        runtime_worker::EXIT_PREPARATION_TIMEOUT,
                    ) {
                        eprintln!("runtime worker did not finish its exit work in time");
                    }
                }
            }
        });
}
