use crate::audio::AudioService;
use crate::hardware_runtime_scheduler::HardwareRuntimeScheduler;
use crate::host_adapter::PiHostAdapter;
use crate::input::MidiMessage;
use crate::keyboard_capture::KeyboardCapture;
use crate::render_loop::RenderWorker;
use crate::runtime_loop::{run_runtime_loop, BoardLoop, LoopInputs, LoopState};
use crate::runtime_output::process_runtime_output;
#[cfg(feature = "profiling")]
use crate::timing_input::{fail_study, TimingInput};
use octessera_hal::encoder_gpio::HardwareEvent;
use playback_runtime::{AudioOptimization, HostMessage, NativeRunner, PlaybackRuntime};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const FAULT_SCENE_TIMEOUT: Duration = Duration::from_millis(750);

mod startup;
#[cfg(all(test, feature = "profiling"))]
mod timing_input_tests;
pub(crate) use startup::{prepare, PreparedRuntime};

pub(crate) struct RaspberryRuntimeConfig {
    pub(crate) audio: Option<AudioService>,
    pub(crate) store_dir: PathBuf,
    pub(crate) samples_dir: PathBuf,
    pub(crate) midi_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
    pub(crate) usb_midi_out_enabled: bool,
    pub(crate) audio_outputs: playback_runtime::AudioOutputSet,
    pub(crate) usb_data_role: playback_runtime::UsbDataRole,
    pub(crate) audio_optimization: AudioOptimization,
    #[cfg(board_raspberry)]
    pub(crate) audio_load_rx: Option<rodio_engine_source::AudioLoadStatusReceiver>,
    pub(crate) midi_rx: crate::runtime_handoff::Receiver<MidiMessage>,
    pub(crate) input_rx: crate::runtime_handoff::Receiver<HostMessage>,
    pub(crate) encoder_rx: crate::runtime_handoff::Receiver<HardwareEvent>,
    pub(crate) early_boot_splash: bool,
    pub(crate) keyboard: KeyboardCapture,
}

pub(crate) fn run(config: RaspberryRuntimeConfig, render_worker: RenderWorker) {
    match prepare(config) {
        Ok(prepared) => prepared.run(render_worker),
        Err(error) => {
            eprintln!("pi runtime preparation failed: {error}");
            let _ = render_worker.publish_shutdown();
        }
    }
}

fn run_scheduler(
    prepared: PreparedRuntime,
    render_worker: RenderWorker,
    initial_rendered_revision: u64,
) {
    if let Err(error) = crate::shutdown_signal::install_signal_handlers() {
        eprintln!("pi shutdown signal handler startup failed: {error}");
    }
    crate::runtime_thread::run_on_runtime_thread(move || {
        scheduler_loop(prepared, render_worker, initial_rendered_revision)
    });
}

fn scheduler_loop(
    prepared: PreparedRuntime,
    render_worker: RenderWorker,
    initial_rendered_revision: u64,
) {
    let PreparedRuntime {
        midi_rx,
        input_rx,
        encoder_rx,
        mut playback,
        mut runner,
        mut adapter,
        candidate_readiness: _,
        keyboard,
        #[cfg(board_raspberry)]
        audio_load_rx,
    } = prepared;
    #[cfg(feature = "profiling")]
    let timing = crate::timing_input::validate_startup(&playback).and_then(|auto_aux| {
        TimingInput::prepare(auto_aux, &mut playback, &mut runner, &mut adapter)
    });
    #[cfg(not(feature = "profiling"))]
    let timing =
        crate::timing_autoplay::start_if_requested(&mut playback, &mut runner, &mut adapter);
    if let Err(error) = &timing {
        #[cfg(feature = "profiling")]
        if std::env::var_os("OCTESSERA_TIMING_AUTOAUX").is_some() {
            fail_study::<PiHostAdapter>(error);
        }
        eprintln!("pi timing input setup failed: {error}");
        let _ = keyboard.shutdown();
        let _ = render_worker.publish_shutdown();
        return;
    }
    let scheduler = HardwareRuntimeScheduler::new(Instant::now(), initial_rendered_revision);
    let mut state = LoopState::new(scheduler);
    #[cfg(feature = "profiling")]
    if let Ok(timing) = timing {
        state.start_study(timing);
    }
    let mut board = RaspberryBoardLoop {
        audio: adapter.audio_service(),
        #[cfg(board_raspberry)]
        audio_load_rx,
    };
    let inputs = LoopInputs {
        midi_rx: &midi_rx,
        input_rx: &input_rx,
        encoder_rx: &encoder_rx,
    };
    #[cfg(all(target_os = "linux", not(board_host)))]
    crate::audio_priority::promote_runtime_thread();
    let result = run_runtime_loop(
        &mut state,
        &mut playback,
        &mut runner,
        &mut adapter,
        &render_worker,
        &inputs,
        &mut board,
    );
    #[cfg(all(target_os = "linux", not(board_host)))]
    crate::audio_priority::demote_runtime_thread();
    if let Err(message) = result {
        present_audio_fault(
            message,
            &mut playback,
            &mut runner,
            &mut adapter,
            &render_worker,
        );
    }
    if let Err(error) = keyboard.shutdown() {
        eprintln!("USB keyboard worker shutdown failed: {error}");
    }
}

struct RaspberryBoardLoop {
    audio: Option<AudioService>,
    #[cfg(board_raspberry)]
    audio_load_rx: Option<rodio_engine_source::AudioLoadStatusReceiver>,
}

impl BoardLoop for RaspberryBoardLoop {
    fn service_audio(
        &mut self,
        _playback: &mut PlaybackRuntime,
        _runner: &mut NativeRunner,
        _adapter: &mut PiHostAdapter,
    ) -> Result<(), String> {
        #[cfg(board_raspberry)]
        if let Some(load_rx) = self.audio_load_rx.as_ref() {
            let output = crate::audio::drain_audio_load_status(load_rx, _playback, false);
            if let Err(error) = process_runtime_output(_playback, _runner, _adapter, output) {
                crate::runtime_dispatch::report_runtime_failure(
                    _adapter,
                    "pi audio load-status output processing failed",
                    error,
                );
            }
        }
        match &self.audio {
            Some(audio) if audio.required_jack_failed() => {
                Err("required Jack audio stream faulted".into())
            }
            _ => Ok(()),
        }
    }

    fn handle_power_request(
        &mut self,
        playback: &PlaybackRuntime,
        runner: &mut NativeRunner,
        adapter: &mut PiHostAdapter,
        render_worker: &RenderWorker,
    ) -> bool {
        crate::raspberry_power::shutdown_if_requested(playback, runner, adapter, render_worker)
    }
}

fn present_audio_fault(
    message: String,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    render_worker: &RenderWorker,
) {
    let error = playback_runtime::RuntimeErrorFacts::new(
        playback_runtime::RuntimeErrorDomain::Audio,
        playback_runtime::RuntimeErrorCode::AudioThreadFailed,
        playback_runtime::RuntimeOperation::AudioThread,
        Some(message),
    );
    match playback.recover_from_facts(error, runner, adapter) {
        Ok(output) => {
            if let Err(error) = process_runtime_output(playback, runner, adapter, output) {
                eprintln!("pi audio fault output processing failed: {error}");
            }
        }
        Err(error) => eprintln!("pi audio fault recovery failed: {error}"),
    }
    if let Err(error) = present_current_scene(playback, runner, render_worker) {
        eprintln!("pi audio fault scene publication failed: {error}");
    }
    let _ = render_worker.publish_shutdown();
}

fn present_current_scene(
    playback: &PlaybackRuntime,
    runner: &mut NativeRunner,
    render_worker: &RenderWorker,
) -> Result<(), String> {
    let scene = runner.capture_display_scene()?;
    let (metrics, error) = playback.native_presentation_state();
    render_worker
        .publish_native_scene(scene, metrics, error)?
        .recv_timeout(FAULT_SCENE_TIMEOUT)
        .map_err(|error| format!("fault scene acknowledgement failed: {error}"))?
        .result
}
