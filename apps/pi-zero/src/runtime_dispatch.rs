use crate::host_adapter::PiHostAdapter;
#[cfg(all(test, board_not_orange))]
use playback_runtime::{CoreRunner, HostAdapter, RunnerMessage};
use playback_runtime::{HostMessage, NativeRunner, PlaybackRuntime};
use std::time::Instant;

pub(crate) use crate::runtime_output::process_runtime_output;

const PLATFORM_RESULT_BUDGET: usize = 4;

/// A failing stop is logged once, not on every tick it stands.
static STOP_FAILURE_LOGGED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

impl crate::runtime_output::PiRuntimeHost for PiHostAdapter {
    #[cfg(board_not_orange)]
    const PREP_BOARD: crate::initial_audio_prep::InitialAudioPrepBoard =
        crate::initial_audio_prep::InitialAudioPrepBoard::Pi;
    #[cfg(board_orange)]
    const PREP_BOARD: crate::initial_audio_prep::InitialAudioPrepBoard =
        crate::initial_audio_prep::InitialAudioPrepBoard::Orange;

    fn dispatch(
        playback: &mut PlaybackRuntime,
        runner: &mut NativeRunner,
        host: &mut Self,
        message: HostMessage,
    ) -> Result<(), String> {
        dispatch_runtime_message(playback, runner, host, message)
    }
    fn core(&self) -> &crate::pi_host_core::PiHostCore {
        &self.core
    }
    fn core_mut(&mut self) -> &mut crate::pi_host_core::PiHostCore {
        &mut self.core
    }
    fn shutdown_pending(&self) -> bool {
        PiHostAdapter::shutdown_pending(self)
    }
    fn poll_recording_status(&self) -> Option<playback_runtime::RuntimeStoreResult> {
        PiHostAdapter::poll_recording_status(self)
    }
    fn prep_audio_service(&self) -> crate::audio::AudioService {
        self.audio_service()
            .expect("initial Pi audio preparation requires an audio service")
    }
    fn drain_prep_host_results(&self, max_results: usize) -> Vec<HostMessage> {
        self.drain_platform_results(max_results)
    }
    fn observe_bluetooth_audio_sink(&mut self, sink: Option<&str>) {
        PiHostAdapter::observe_bluetooth_audio_sink(self, sink);
    }
}

/// Input path for both boards: transfer input first, then the runtime.
pub(crate) fn dispatch(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    message: HostMessage,
) -> Result<(), String> {
    if adapter.shutdown_pending() {
        return Ok(());
    }
    // A full-screen runtime error is drawn over the restore question, so it gets the press first.
    let dispatch_input = playback.shows_full_screen_error()
        || adapter.handle_transfer_input(&message, runner.drawn_transfer_question());
    while let Some(status) = adapter.take_transfer_status() {
        if let Err(error) = dispatch_runtime_message(playback, runner, adapter, status) {
            eprintln!("pi transfer status dispatch failed: {error}");
            break;
        }
    }
    service_transport_stop(playback, runner, adapter)?;
    if !dispatch_input {
        return Ok(());
    }
    let message = crate::hardware_runtime_scheduler::prepare_dispatch_message(playback, message);
    dispatch_runtime_message(playback, runner, adapter, message)
}

/// Stops a playing transport when an export or restore asked for it, and says so once it no
/// longer plays; a paused or stopped one is left as it is for an export. A request that is still
/// standing is retried on the next tick. Every tick polls this, so an idle board answers
/// without waiting for an input.
fn service_transport_stop(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) -> Result<(), String> {
    let Some(stop) = adapter.transport_stop_requested() else {
        return Ok(());
    };
    let playing = crate::hardware_runtime_scheduler::is_playing(playback);
    if playing || stop == crate::user_data_transfer::TransportStop::Always {
        if let Err(error) =
            dispatch_runtime_message(playback, runner, adapter, HostMessage::TransportStop)
        {
            if !STOP_FAILURE_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                eprintln!("pi transport stop for a backup failed: {error}");
            }
            return Ok(());
        }
    }
    if !crate::hardware_runtime_scheduler::is_playing(playback) {
        STOP_FAILURE_LOGGED.store(false, std::sync::atomic::Ordering::Relaxed);
        adapter.transport_stopped(stop);
    }
    Ok(())
}

pub fn dispatch_runtime_message(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    host_message: HostMessage,
) -> Result<(), String> {
    let output = playback.dispatch_host_message_music_first(host_message, runner, adapter)?;
    process_runtime_output(playback, runner, adapter, output)?;
    if let Some(message) = adapter.take_manual_save(playback, runner) {
        let output = playback.dispatch_host_message_music_first(message, runner, adapter)?;
        process_runtime_output(playback, runner, adapter, output)?;
    }
    Ok(())
}

#[cfg_attr(not(feature = "profiling"), allow(unused_variables))]
pub fn report_runtime_failure(adapter: &PiHostAdapter, prefix: &str, error: String) {
    #[cfg(feature = "profiling")]
    if adapter.timing_evidence.is_some() {
        crate::timing_input::fail_study::<PiHostAdapter>(error);
    }
    eprintln!("{prefix}: {error}");
}

/// Reports a failure the loop meets again at every wake, as a runner tick that keeps failing is
/// retried at once, at most once a second for each failure site.
#[derive(Default)]
pub(crate) struct RepeatedFailureLog {
    last: Vec<(&'static str, Instant)>,
}

impl RepeatedFailureLog {
    pub(crate) fn report(&mut self, adapter: &PiHostAdapter, prefix: &'static str, error: String) {
        if self.due(prefix, Instant::now()) {
            report_runtime_failure(adapter, prefix, error);
        }
    }

    fn due(&mut self, prefix: &'static str, now: Instant) -> bool {
        let Some(index) = self.last.iter().position(|(site, _)| *site == prefix) else {
            self.last.push((prefix, now));
            return true;
        };
        let quiet = now.duration_since(self.last[index].1) < std::time::Duration::from_secs(1);
        if !quiet {
            self.last[index].1 = now;
        }
        !quiet
    }
}

pub fn handle_deferred_host_work(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) -> Result<(), String> {
    if adapter.shutdown_pending() {
        return Ok(());
    }
    service_transport_stop(playback, runner, adapter)?;
    let responses = runner.poll_deferred_menu_apply_music_first()?;
    if !responses.is_empty() {
        let output = playback.dispatch_runner_messages(responses, runner, adapter)?;
        process_runtime_output(playback, runner, adapter, output)?;
    }
    if adapter.shutdown_pending() {
        return Ok(());
    }
    for result in adapter.flush_native_persistence_at(playback, runner, Instant::now(), false) {
        #[cfg(feature = "profiling")]
        if let Some(evidence) = adapter.timing_evidence.as_mut() {
            evidence.record_host_message(&result);
        }
        dispatch_runtime_message(playback, runner, adapter, result)?;
    }
    if let Some(changed) = adapter.poll_sd_card(Instant::now()) {
        dispatch_runtime_message(playback, runner, adapter, changed)?;
    }
    for result in adapter.drain_platform_results_for_runner(runner, PLATFORM_RESULT_BUDGET) {
        if adapter.shutdown_pending() {
            break;
        }
        #[cfg(feature = "profiling")]
        if let Some(evidence) = adapter.timing_evidence.as_mut() {
            evidence.record_host_message(&result);
        }
        dispatch_runtime_message(playback, runner, adapter, result)?;
    }
    Ok(())
}

#[cfg(all(test, board_not_orange))]
mod duck_slot_tests;
#[cfg(all(test, board_not_orange))]
mod native_autosave_tests;
#[cfg(all(test, board_not_orange))]
mod patch_load_repeat_tests;
#[cfg(test)]
mod repeated_failure_tests;

#[cfg(all(test, board_not_orange))]
fn dispatch_and_ingest<R: CoreRunner, H: HostAdapter>(
    playback: &mut PlaybackRuntime,
    runner: &mut R,
    adapter: &mut H,
    host_message: HostMessage,
) -> Result<(), String> {
    playback
        .dispatch(
            playback_runtime::RuntimeDispatchInput::HostMessage(host_message),
            runner,
            adapter,
        )
        .map(|_| ())
}

#[cfg(all(test, board_not_orange))]
mod tests {
    use super::*;
    use crate::runtime_output::observe_snapshot_messages;
    use platform_core::MusicalEvent;
    use playback_runtime::RuntimeConfig;
    use playback_runtime::RuntimePlatformEffect;
    use serde_json::json;

    #[derive(Default)]
    struct FakeRunner;

    impl CoreRunner for FakeRunner {
        fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
            match message {
                HostMessage::DeviceInput { .. } => Ok(vec![RunnerMessage::AudioCommands {
                    commands: vec![playback_runtime::RuntimeAudioCommand::SetMasterVolume {
                        generation: 0,
                        volume_pct: 75.0,
                    }],
                }]),
                _ => Ok(Vec::new()),
            }
        }

        fn send_system_store_result(
            &mut self,
            _message: HostMessage,
        ) -> Result<
            (
                Vec<RunnerMessage>,
                Option<playback_runtime::RuntimeStoreResult>,
            ),
            String,
        > {
            Err("System store result not supported by fake runner".into())
        }
    }

    #[derive(Default)]
    struct CountingHostAdapter {
        audio_commands: usize,
    }

    impl HostAdapter for CountingHostAdapter {
        fn handle_tempo_anchor(
            &mut self,
            _anchor: &playback_runtime::TempoAnchor,
            _at: Option<std::time::Instant>,
        ) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }

        fn handle_musical_event(
            &mut self,
            _event: &MusicalEvent,
            _at: Option<std::time::Instant>,
        ) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }

        fn handle_platform_effect(
            &mut self,
            _request: &playback_runtime::RuntimePlatformRequest,
        ) -> Result<Vec<HostMessage>, playback_runtime::RuntimeAdapterError> {
            Ok(Vec::new())
        }

        fn handle_audio_command(
            &mut self,
            _command: &playback_runtime::RuntimeAudioCommand,
        ) -> Result<(), playback_runtime::RuntimeAdapterError> {
            self.audio_commands += 1;
            Ok(())
        }

        fn handle_midi_message(
            &mut self,
            _bytes: &[u8],
            _at: Option<std::time::Instant>,
        ) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }

        fn silence_internal_audio(&mut self) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }

        fn panic_external_midi(&mut self) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }
    }

    #[derive(Default)]
    struct FollowUpRunner {
        runtime_results: usize,
    }

    impl CoreRunner for FollowUpRunner {
        fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
            match message {
                HostMessage::DeviceInput { .. } => Ok(vec![RunnerMessage::PlatformEffects {
                    effects: vec![RuntimePlatformEffect::StoreLoadDefault],
                }]),
                HostMessage::RuntimeResult { .. } => {
                    self.runtime_results += 1;
                    Ok(Vec::new())
                }
                _ => Ok(Vec::new()),
            }
        }

        fn send_system_store_result(
            &mut self,
            _message: HostMessage,
        ) -> Result<
            (
                Vec<RunnerMessage>,
                Option<playback_runtime::RuntimeStoreResult>,
            ),
            String,
        > {
            Err("System store result not supported by fake runner".into())
        }
    }

    #[derive(Default)]
    struct FollowUpHostAdapter;

    impl HostAdapter for FollowUpHostAdapter {
        fn handle_tempo_anchor(
            &mut self,
            _anchor: &playback_runtime::TempoAnchor,
            _at: Option<std::time::Instant>,
        ) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }

        fn handle_musical_event(
            &mut self,
            _event: &MusicalEvent,
            _at: Option<std::time::Instant>,
        ) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }

        fn handle_platform_effect(
            &mut self,
            _request: &playback_runtime::RuntimePlatformRequest,
        ) -> Result<Vec<HostMessage>, playback_runtime::RuntimeAdapterError> {
            Ok(vec![HostMessage::RuntimeResult {
                result: playback_runtime::RuntimeStoreResult::LoadDefaultResult { payload: None },
            }])
        }

        fn handle_audio_command(
            &mut self,
            _command: &playback_runtime::RuntimeAudioCommand,
        ) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }

        fn handle_midi_message(
            &mut self,
            _bytes: &[u8],
            _at: Option<std::time::Instant>,
        ) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }

        fn silence_internal_audio(&mut self) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }

        fn panic_external_midi(&mut self) -> Result<(), playback_runtime::RuntimeAdapterError> {
            Ok(())
        }
    }

    #[test]
    fn dispatch_ingests_runner_responses_once() {
        let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
        let mut runner = FakeRunner;
        let mut adapter = CountingHostAdapter::default();

        dispatch_and_ingest(
            &mut playback,
            &mut runner,
            &mut adapter,
            HostMessage::DeviceInput {
                input: json!({}),
                request_snapshot: None,
            },
        )
        .unwrap();

        assert_eq!(adapter.audio_commands, 1);
    }

    #[test]
    fn dispatch_processes_platform_effect_follow_ups() {
        let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
        let mut runner = FollowUpRunner::default();
        let mut adapter = FollowUpHostAdapter;

        dispatch_and_ingest(
            &mut playback,
            &mut runner,
            &mut adapter,
            HostMessage::DeviceInput {
                input: json!({}),
                request_snapshot: None,
            },
        )
        .unwrap();

        assert_eq!(runner.runtime_results, 1);
    }

    #[test]
    fn accepted_snapshot_ingestion_updates_raspberry_keyboard_gate() {
        let root = crate::test_temp_dir::unique_temp_path("octessera-pi-keyboard-snapshot");
        let mut adapter = PiHostAdapter::new_with_data_role(
            None,
            root.join("store"),
            root.join("samples"),
            std::sync::Arc::new(|_| {}),
            false,
            playback_runtime::AudioOutputSet::jack(),
            playback_runtime::UsbDataRole::Host,
        );
        let control = crate::keyboard_capture::KeyboardCaptureControl::new(true);
        adapter.core.set_keyboard_capture_control(control.clone());
        observe_snapshot_messages(
            &adapter,
            &[RunnerMessage::Snapshot {
                snapshot: json!({ "hdmi": { "mode": "live-grid" } }),
                oled: None,
            }],
        );
        assert!(control.is_enabled());
        observe_snapshot_messages(
            &adapter,
            &[RunnerMessage::Snapshot {
                snapshot: json!({ "hdmi": { "mode": "terminal" } }),
                oled: None,
            }],
        );
        assert!(!control.is_enabled());
        let _ = std::fs::remove_dir_all(root);
    }
}
