use super::*;
use crate::runtime_loop::{run_runtime_loop, BoardLoop, LoopInputs, LoopState};
use playback_runtime::CoreRunner;

#[cfg(test)]
mod keyboard_tests;
#[cfg(all(test, feature = "profiling"))]
mod timing_input_tests;

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_prepared_runtime(
    prepared: PreparedRuntime,
    seesaw: &SeesawIo,
    encoder_rx: &crate::runtime_handoff::Receiver<HardwareEvent>,
    render: &RenderWorker,
    audio_manager: &mut AudioManager,
    candidate_readiness: &mut CandidateReadiness,
    midi_rx: crate::runtime_handoff::Receiver<MidiMessage>,
    initial_rendered: bool,
) -> Result<(), String> {
    let PreparedRuntime {
        mut playback,
        mut runner,
        mut host,
    } = prepared;
    let audio = host
        .audio_service()
        .expect("Orange host always owns its audio service");
    let initial_published_revision = if initial_rendered {
        playback.last_snapshot_revision()
    } else {
        0
    };
    let mut scheduler = HardwareRuntimeScheduler::new(Instant::now(), initial_published_revision);
    let mut readiness_gate = OrangeStartupReadinessGate::new(initial_rendered);
    check_orange_audio(audio_manager, &audio)?;
    let result = (|| {
        let initial_audio_prep = wait_for_initial_audio_prep(&mut playback, &mut runner, &mut host);
        readiness_gate.acknowledge_initial_audio_prep(initial_audio_prep)?;
        let metrics = audio_manager.drain_audio_load_status(&mut playback);
        process_runtime_output(&mut playback, &mut runner, &mut host, metrics)?;
        scheduler.observe_snapshot(Instant::now(), &playback);
        if !initial_rendered {
            let rendered = crate::runtime_init::publish_initial_scene(
                &playback,
                &mut runner,
                &mut host,
                render,
            );
            if let Ok(revision) = rendered {
                scheduler.record_native_scene_capture(Instant::now(), revision);
            }
            readiness_gate.acknowledge_initial_write(rendered.map(|_| ()))?;
        }
        check_orange_audio(audio_manager, &audio)?;
        #[cfg(feature = "profiling")]
        let timing_autoaux = crate::timing_input::validate_startup(&playback)?;
        readiness_gate.try_mark_ready(
            audio_manager.required_jack_runtime_status(),
            candidate_readiness,
        )?;
        #[cfg(feature = "profiling")]
        let timing_input = crate::timing_input::TimingInput::prepare(
            timing_autoaux,
            &mut playback,
            &mut runner,
            &mut host,
        )?;
        #[cfg(not(feature = "profiling"))]
        crate::timing_autoplay::start_if_requested(&mut playback, &mut runner, &mut host)?;
        let mut state = LoopState::new(scheduler);
        #[cfg(feature = "profiling")]
        state.start_study(timing_input);
        let mut board = OrangeBoardLoop {
            audio_manager: &mut *audio_manager,
            audio: &audio,
            readiness_gate: &mut readiness_gate,
            candidate_readiness: &mut *candidate_readiness,
        };
        let inputs = LoopInputs {
            midi_rx: &midi_rx,
            input_rx: &seesaw.input_rx,
            encoder_rx,
        };
        #[cfg(all(target_os = "linux", not(board_host)))]
        crate::audio_priority::promote_runtime_thread();
        let loop_result = run_runtime_loop(
            &mut state,
            &mut playback,
            &mut runner,
            &mut host,
            render,
            &inputs,
            &mut board,
        );
        #[cfg(all(target_os = "linux", not(board_host)))]
        crate::audio_priority::demote_runtime_thread();
        loop_result
    })();
    match (result, host.take_power_request()) {
        (Ok(()), Some(request)) => {
            let action = match request {
                crate::host_adapter::PowerRequest::Reboot => PowerAction::Reboot,
                crate::host_adapter::PowerRequest::Shutdown => PowerAction::Shutdown,
                crate::host_adapter::PowerRequest::RestartApp => PowerAction::RestartApp,
            };
            match crate::host_power_lifecycle::run_ordinary_power_lifecycle(
                &playback,
                &mut runner,
                &mut host,
                render,
                action,
                lifecycle::submit_orange_power,
            ) {
                PowerLifecycleResult::Submitted => Ok(()),
                PowerLifecycleResult::Failed(failure) => {
                    eprintln!("Orange power lifecycle failed: {failure}");
                    Err(failure.to_string())
                }
                PowerLifecycleResult::Duplicate => {
                    Err("Orange power lifecycle rejected a duplicate request".into())
                }
            }
        }
        (Ok(()), None) => host
            .silence_internal_audio()
            .map_err(|error| error.to_string()),
        (Err(error), Some(_ordinary_request)) => Err(error),
        (Err(error), None) => {
            let _ = host.silence_internal_audio();
            Err(error)
        }
    }
}

/// Reports terminal audio diagnostics, then fails unless Jack is healthy and every selected route
/// is ready.
fn check_orange_audio(
    audio_manager: &mut AudioManager,
    audio: &AudioService,
) -> Result<(), String> {
    audio_manager.report_runtime_terminal_diagnostics();
    ensure_required_audio_health(audio_manager.required_jack_runtime_status())?;
    audio.ensure_route_readiness()?;
    audio_manager.ensure_selected_routes()
}

struct OrangeBoardLoop<'a> {
    audio_manager: &'a mut AudioManager,
    audio: &'a AudioService,
    readiness_gate: &'a mut OrangeStartupReadinessGate,
    candidate_readiness: &'a mut CandidateReadiness,
}

impl BoardLoop for OrangeBoardLoop<'_> {
    fn service_audio(
        &mut self,
        playback: &mut PlaybackRuntime,
        runner: &mut NativeRunner,
        adapter: &mut PiHostAdapter,
    ) -> Result<(), String> {
        if self.audio_manager.recover_audio_if_due() {
            runner.internal_audio_silenced();
        }
        let metrics = self.audio_manager.drain_audio_load_status(playback);
        if let Err(error) = process_runtime_output(playback, runner, adapter, metrics) {
            crate::runtime_dispatch::report_runtime_failure(
                adapter,
                "pi audio load-status output processing failed",
                error,
            );
        }
        check_orange_audio(self.audio_manager, self.audio)?;
        self.readiness_gate.try_mark_ready(
            self.audio_manager.required_jack_runtime_status(),
            self.candidate_readiness,
        )
    }

    fn handle_power_request(
        &mut self,
        _playback: &PlaybackRuntime,
        _runner: &mut NativeRunner,
        adapter: &mut PiHostAdapter,
        _render_worker: &RenderWorker,
    ) -> bool {
        adapter.shutdown_pending()
    }
}
