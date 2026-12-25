use super::*;
#[cfg(board_not_orange)]
use crate::test_hang_guard::TEST_HANG_GUARD;
use playback_runtime::{oled_frame::OledPresentationMetrics, NativeRunner, NativeRunnerConfig};
#[cfg(board_not_orange)]
use playback_runtime::{
    CoreRunner, HostAdapter, HostMessage, MusicalEvent, PadEvent, PlaybackRuntime,
    RuntimeAdapterError, RuntimeAudioCommand, RuntimeConfig, RuntimePlatformRequest, SyncSource,
};
#[cfg(board_not_orange)]
use std::sync::mpsc;
#[cfg(board_not_orange)]
use std::time::Duration;

#[cfg(board_not_orange)]
mod side_output_tests;

#[cfg(board_not_orange)]
#[derive(Default)]
struct RecordingHost {
    musical_events: Vec<MusicalEvent>,
    audio_commands: Vec<RuntimeAudioCommand>,
}

#[cfg(board_not_orange)]
impl HostAdapter for RecordingHost {
    fn handle_tempo_anchor(
        &mut self,
        _anchor: &playback_runtime::TempoAnchor,
        _at: Option<std::time::Instant>,
    ) -> Result<(), playback_runtime::RuntimeAdapterError> {
        Ok(())
    }

    fn handle_musical_event(
        &mut self,
        event: &MusicalEvent,
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.musical_events.push(event.clone());
        Ok(())
    }
    fn handle_pad_event(
        &mut self,
        _event: &PadEvent,
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }
    fn handle_platform_effect(
        &mut self,
        _request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        Ok(Vec::new())
    }
    fn handle_audio_command(
        &mut self,
        command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        self.audio_commands.push(command.clone());
        Ok(())
    }
    fn handle_midi_message(
        &mut self,
        _bytes: &[u8],
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }
    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }
    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }
}

#[test]
fn native_latest_slot_supersedes_without_false_success() {
    let worker = RenderWorker::terminated_for_test();
    worker.state.0.lock().unwrap().initial_scene_rendered = true;
    let payload: serde_json::Value = playback_runtime::pi_default_config();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.skip_startup_splash();
    let first = runner.capture_display_scene().unwrap();
    let first_generation = first.generation();
    let first_ack = worker
        .publish_native_scene(first, OledPresentationMetrics::default(), None)
        .unwrap();
    let latest = runner.capture_display_scene().unwrap();
    let latest_generation = latest.generation();
    let latest_ack = worker
        .publish_native_scene(latest, OledPresentationMetrics::default(), None)
        .unwrap();
    let result = first_ack.try_recv().unwrap();
    assert_eq!(result.generation, first_generation);
    assert!(result.result.is_err());
    assert!(result.frame_revision.is_none());
    assert!(latest_ack.try_recv().is_err());
    assert!(matches!(&worker.state.0.lock().unwrap().scene,
        Some(scene) if scene.scene.generation() == latest_generation));
}

#[test]
#[cfg(board_not_orange)]
fn native_help_scene_supersedes_pending_ordinary_scene_with_failure_ack() {
    let worker = RenderWorker::terminated_for_test();
    worker.state.0.lock().unwrap().initial_scene_rendered = true;
    let payload: serde_json::Value = playback_runtime::pi_default_config();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.skip_startup_splash();
    for pressed in [true, false] {
        runner
            .send(HostMessage::DeviceInput {
                input: serde_json::json!({"type":"button_s","pressed":pressed}),
                request_snapshot: None,
            })
            .unwrap();
    }
    let ordinary = runner.capture_display_scene().unwrap();
    let ordinary_generation = ordinary.generation();
    let ordinary_ack = worker
        .publish_native_scene(ordinary, OledPresentationMetrics::default(), None)
        .unwrap();
    for input in [
        serde_json::json!({"type":"button_shift","pressed":true}),
        serde_json::json!({"type":"button_fn","pressed":true}),
        serde_json::json!({"type":"encoder_press","id":"main"}),
    ] {
        runner
            .send_music_first(HostMessage::DeviceInput {
                input,
                request_snapshot: Some(false),
            })
            .unwrap();
    }
    let help = runner.capture_display_scene().unwrap();
    let help_generation = help.generation();
    assert_eq!(help.into_snapshot()["display"]["title"], "Help: Build");
    let _help_ack = worker
        .publish_native_scene(
            runner.capture_display_scene().unwrap(),
            OledPresentationMetrics::default(),
            None,
        )
        .unwrap();
    let superseded = ordinary_ack.try_recv().unwrap();
    assert_eq!(superseded.generation, ordinary_generation);
    assert!(superseded.result.is_err());
    assert!(matches!(&worker.state.0.lock().unwrap().scene,
        Some(scene) if scene.scene.generation() >= help_generation));
}

#[test]
#[cfg(board_not_orange)]
fn native_worker_returns_physically_accepted_typed_frame() {
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output_failing_writes(1),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    worker.state.0.lock().unwrap().initial_scene_rendered = true;
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let scene = runner.capture_display_scene().unwrap();
    let generation = scene.generation();
    let ack = worker
        .publish_native_scene(scene, OledPresentationMetrics::default(), None)
        .unwrap();
    let accepted = ack.recv_timeout(TEST_HANG_GUARD).expect("typed frame ack");
    assert_eq!(accepted.generation, generation);
    assert!(accepted.result.is_ok());
    let revision = accepted.frame_revision.unwrap();
    assert!(revision > 0);
    worker.publish_shutdown().unwrap();
}

#[test]
#[cfg(board_not_orange)]
fn native_worker_sends_master_contrast_once_per_brightness_change() {
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let (oled, contrast_writes) =
        crate::render::test_oled_output::fake_oled_output_recording_contrast();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled,
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    worker.state.0.lock().unwrap().initial_scene_rendered = true;
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let publish = |runner: &mut NativeRunner| {
        let scene = runner.capture_display_scene().unwrap();
        let ack = worker
            .publish_native_scene(scene, OledPresentationMetrics::default(), None)
            .unwrap();
        assert!(ack
            .recv_timeout(TEST_HANG_GUARD)
            .expect("contrast scene ack")
            .result
            .is_ok());
    };
    publish(&mut runner);
    publish(&mut runner);
    let mut payload: serde_json::Value = playback_runtime::pi_default_config();
    payload["runtimeConfig"]["displayBrightness"] = serde_json::json!(7);
    runner.apply_config_payload(payload).unwrap();
    publish(&mut runner);
    publish(&mut runner);
    assert_eq!(*contrast_writes.lock().unwrap(), vec![11, 6]);
    worker.publish_shutdown().unwrap();
}

#[test]
#[cfg(board_not_orange)]
fn unchanged_scene_generation_is_acknowledged_without_a_new_frame_revision() {
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    worker.state.0.lock().unwrap().initial_scene_rendered = true;
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let payload: serde_json::Value = playback_runtime::pi_default_config();
    runner.apply_config_payload(payload).unwrap();
    runner.skip_startup_splash();
    runner.test_set_display_time(std::time::Instant::now());
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = RecordingHost::default();
    playback
        .dispatch_runner_messages(
            runner.messages_with_snapshot().unwrap(),
            &mut runner,
            &mut host,
        )
        .unwrap();
    for pressed in [true, false] {
        playback
            .dispatch_host_message_music_first(
                HostMessage::DeviceInput {
                    input: serde_json::json!({"type":"button_s","pressed":pressed}),
                    request_snapshot: None,
                },
                &mut runner,
                &mut host,
            )
            .unwrap();
    }
    playback
        .advance_duration_music_first_with_output(
            Duration::from_millis(500),
            &mut runner,
            &mut host,
        )
        .unwrap();
    runner.test_advance_display_time(Duration::from_millis(220));
    let first = runner.capture_display_scene().unwrap();
    let first_generation = first.generation();
    let first_ack = worker
        .publish_native_scene(first, OledPresentationMetrics::default(), None)
        .unwrap();
    let accepted_first = first_ack
        .recv_timeout(TEST_HANG_GUARD)
        .expect("first scene ack");
    assert!(accepted_first.result.is_ok());

    playback
        .advance_duration_music_first_with_output(
            Duration::from_millis(500),
            &mut runner,
            &mut host,
        )
        .unwrap();
    runner.test_advance_display_time(Duration::from_millis(220));
    let second = runner.capture_display_scene().unwrap();
    let second_generation = second.generation();
    let second_ack = worker
        .publish_native_scene(second, OledPresentationMetrics::default(), None)
        .unwrap();
    let accepted_second = second_ack
        .recv_timeout(TEST_HANG_GUARD)
        .expect("second scene ack");

    assert_ne!(first_generation, second_generation);
    assert_eq!(accepted_second.generation, second_generation);
    assert!(accepted_second.result.is_ok());
    assert_eq!(
        accepted_second.frame_revision,
        accepted_first.frame_revision
    );
    worker.publish_shutdown().unwrap();
}

#[test]
#[cfg(board_not_orange)]
fn native_to_terminal_source_revision_collision_acknowledges_preserving_teardown() {
    let root = std::env::temp_dir().join(format!(
        "octessera-native-terminal-recording-{}",
        std::process::id()
    ));
    let (audio, _, _, _) = crate::audio::test_service_with_recording_dir(root.clone());
    audio.start_recording_audio_oled_with_seed(1, None).unwrap();
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    worker.state.0.lock().unwrap().initial_scene_rendered = true;
    worker.set_recording_audio(audio.clone());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let scene = runner.capture_display_scene().unwrap();
    let native_ack = worker
        .publish_native_scene(scene, OledPresentationMetrics::default(), None)
        .unwrap();
    let accepted = native_ack
        .recv_timeout(TEST_HANG_GUARD)
        .expect("native scene ack");
    assert!(accepted.result.is_ok());

    worker
        .publish_terminal_preserving(
            super::test_scenes::test_scene(),
            OledPresentationMetrics::default(),
            None,
        )
        .unwrap();
    assert!(worker.is_terminated());
    audio.test_push_recording_samples(&vec![0; 8_820]).unwrap();
    let recording = audio.stop_recording_with_outcome().unwrap().unwrap();
    assert!(recording.frames_written > 0);
    let _ = std::fs::remove_dir_all(root);
}

pub(super) fn wait_for_test_native_render_gate(state: &Arc<(Mutex<RenderState>, Condvar)>) {
    let gate = state
        .0
        .lock()
        .ok()
        .and_then(|mut state| state.native_render_gate.take());
    if let Some((entered, release)) = gate {
        let _ = entered.send(());
        let _ = release.recv();
    }
}
