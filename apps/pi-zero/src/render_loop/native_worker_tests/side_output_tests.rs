use super::*;

#[test]
#[cfg(board_not_orange)]
fn worker_submits_accepted_native_frame_to_existing_audio_recording_ingress() {
    let root = std::env::temp_dir().join(format!(
        "octessera-native-render-recording-{}",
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
    runner.skip_startup_splash();
    let scene = runner.capture_display_scene().unwrap();
    let ack = worker
        .publish_native_scene(scene, OledPresentationMetrics::default(), None)
        .unwrap();
    let result = ack
        .recv_timeout(TEST_HANG_GUARD)
        .expect("recorded scene ack");
    assert!(result.result.is_ok());
    assert!(result.frame_revision.is_some());
    let mut sentinel = media_recording::LedColors::DARK;
    sentinel.grid[0] = [1, 2, 3];
    audio.submit_led_colors(sentinel).unwrap();
    let unchanged_oled = runner.capture_display_scene().unwrap();
    let ack = worker
        .publish_native_scene(unchanged_oled, OledPresentationMetrics::default(), None)
        .unwrap();
    assert!(ack
        .recv_timeout(TEST_HANG_GUARD)
        .expect("second recorded scene ack")
        .result
        .is_ok());
    assert_ne!(audio.latest_led_colors(), Some(sentinel));
    audio.test_push_recording_samples(&vec![0; 8_820]).unwrap();
    let recording = audio.stop_recording_with_outcome().unwrap().unwrap();
    assert!(recording.frames_written > 0);
    worker.publish_shutdown().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
#[cfg(board_not_orange)]
fn blocked_worker_publishes_beat_onset_then_expiry_without_blocking_scene_submit() {
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    worker.state.0.lock().unwrap().initial_scene_rendered = true;
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    worker.state.0.lock().unwrap().native_render_gate = Some((entered_tx, release_rx));
    let payload: serde_json::Value = playback_runtime::pi_default_config();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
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
    assert_eq!(
        playback.last_status().unwrap().transport,
        playback_runtime::RuntimeTransportState::Playing
    );
    let onset_output = playback
        .advance_duration_music_first_with_output(
            Duration::from_millis(500),
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert!(!onset_output
        .messages
        .iter()
        .any(|message| matches!(message, playback_runtime::RunnerMessage::Snapshot { .. })));
    assert!(!host.musical_events.is_empty());
    host.musical_events.clear();
    let onset = runner.capture_display_scene().unwrap();
    let onset_generation = onset.generation();
    let onset_ack = worker
        .publish_native_scene(onset, OledPresentationMetrics::default(), None)
        .unwrap();
    entered_rx
        .recv_timeout(TEST_HANG_GUARD)
        .expect("render gate entered");

    let pulse_before = playback.last_status().unwrap().current_ppqn_pulse;
    for _ in 0..4 {
        let continued = playback
            .advance_duration_music_first_with_output(
                Duration::from_millis(8),
                &mut runner,
                &mut host,
            )
            .unwrap();
        assert!(!continued
            .messages
            .iter()
            .any(|message| matches!(message, playback_runtime::RunnerMessage::Snapshot { .. })));
    }
    assert!(playback.last_status().unwrap().current_ppqn_pulse > pulse_before);
    assert!(onset_ack.try_recv().is_err());
    release_tx.send(()).unwrap();
    let onset_frame = onset_ack
        .recv_timeout(TEST_HANG_GUARD)
        .expect("onset scene ack");

    runner.test_advance_display_time(Duration::from_millis(220));
    let expiry_messages = runner
        .send_music_first(HostMessage::TransportPulseStep {
            pulses: 0,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
    assert!(!expiry_messages
        .iter()
        .any(|message| matches!(message, playback_runtime::RunnerMessage::Snapshot { .. })));
    let expiry = runner.capture_display_scene().unwrap();
    let expiry_generation = expiry.generation();
    let expiry_ack = worker
        .publish_native_scene(expiry, OledPresentationMetrics::default(), None)
        .unwrap();
    let expiry_frame = expiry_ack
        .recv_timeout(TEST_HANG_GUARD)
        .expect("expiry scene ack");
    assert_eq!(onset_frame.generation, onset_generation);
    assert_eq!(expiry_frame.generation, expiry_generation);
    assert!(onset_frame.result.is_ok());
    assert!(expiry_frame.result.is_ok());
    let onset_revision = onset_frame.frame_revision.unwrap();
    let expiry_revision = expiry_frame.frame_revision.unwrap();
    assert!(expiry_revision > onset_revision);
    runner.acknowledge_display_scene(onset_generation, None);
    assert!(runner.display_scene_pending());
    runner.acknowledge_display_scene(expiry_generation, None);
    assert!(!runner.display_scene_pending());
    worker.publish_shutdown().unwrap();
}
