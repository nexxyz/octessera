use crate::audio::AudioManager;
use crate::audio_stream_health::AudioStreamStatus;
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
use playback_runtime::{AudioOptimization, CoreRunner, HostMessage, NativeRunner, PlaybackRuntime};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const FAULT_SCENE_TIMEOUT: Duration = Duration::from_millis(750);

#[cfg(test)]
mod board_loop_tests;
mod startup;
#[cfg(all(test, feature = "profiling"))]
mod timing_input_tests;
pub(crate) use startup::{prepare, PreparedRuntime};

pub(crate) struct RaspberryRuntimeConfig {
    pub(crate) audio: Option<AudioManager>,
    pub(crate) store_dir: PathBuf,
    pub(crate) samples_dir: PathBuf,
    pub(crate) midi_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
    pub(crate) usb_midi_out_enabled: bool,
    pub(crate) audio_outputs: playback_runtime::AudioOutputSet,
    pub(crate) usb_data_role: playback_runtime::UsbDataRole,
    pub(crate) audio_optimization: AudioOptimization,
    pub(crate) midi_rx: crate::runtime_handoff::Receiver<MidiMessage>,
    pub(crate) input_rx: crate::runtime_handoff::Receiver<HostMessage>,
    pub(crate) encoder_rx: crate::runtime_handoff::Receiver<HardwareEvent>,
    pub(crate) keyboard: KeyboardCapture,
}

fn run_scheduler(
    prepared: PreparedRuntime,
    render_worker: RenderWorker,
    initial_rendered_revision: u64,
) {
    if let Err(error) = crate::shutdown_signal::install_signal_handlers() {
        eprintln!("pi shutdown signal handler startup failed: {error}");
    }
    scheduler_loop(prepared, render_worker, initial_rendered_revision);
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
        audio_manager,
    } = prepared;
    #[cfg(feature = "profiling")]
    let load = crate::timing_load::TimingLoad::from_env(Instant::now(), &runner)
        .unwrap_or_else(|error| fail_study::<PiHostAdapter>(error));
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
        state.start_study(timing, load);
    }
    let mut board = RaspberryBoardLoop { audio_manager };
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
    audio_manager: Option<AudioManager>,
}

impl BoardLoop for RaspberryBoardLoop {
    fn service_audio(
        &mut self,
        playback: &mut PlaybackRuntime,
        runner: &mut NativeRunner,
        adapter: &mut PiHostAdapter,
    ) -> Result<(), String> {
        let Some(audio_manager) = self.audio_manager.as_mut() else {
            return Ok(());
        };
        if audio_manager.detach_audio_if_lost() {
            runner.internal_audio_silenced();
        }
        let output = audio_manager.drain_audio_load_status(playback);
        if let Err(error) = process_runtime_output(playback, runner, adapter, output) {
            crate::runtime_dispatch::report_runtime_failure(
                adapter,
                "pi audio load-status output processing failed",
                error,
            );
        }
        audio_manager.report_runtime_terminal_diagnostics();
        if audio_manager.required_jack_runtime_status() == AudioStreamStatus::Terminal {
            return Err("required Jack audio stream faulted".into());
        }
        Ok(())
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
