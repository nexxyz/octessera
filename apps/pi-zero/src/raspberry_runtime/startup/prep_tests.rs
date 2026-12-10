use super::*;
use crate::audio::{test_service_with_prep_worker, test_service_with_recording_dir};
use crate::candidate_readiness::CandidateReadiness;
use crate::hardware_runtime_scheduler::HardwareRuntimeScheduler;
use crate::render::{HardwareRenderTargets, OLED_FRAME_BYTES};
use crate::render_loop::RenderWorker;
use crate::test_media::avi_video_payloads;
use playback_runtime::{
    CoreRunner, HostAdapter, RunnerMessage, RuntimeAudioCommand, RuntimeStoreResult,
};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

#[test]
fn pi_startup_accepts_the_native_runner_initial_audio_result_shape() {
    let audio = test_service_with_prep_worker();
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-native-runner-prep");
    let mut adapter = PiHostAdapter::new(
        Some(audio),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        playback_runtime::AudioOutputSet::jack(),
    );
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let messages = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadDefaultResult { payload: None },
        })
        .unwrap();
    let command = messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => commands.iter().find_map(|command| {
                matches!(
                    command,
                    RuntimeAudioCommand::SetAudioConfig {
                        request_id: None,
                        ..
                    }
                )
                .then(|| command.clone())
            }),
            _ => None,
        })
        .expect("NativeRunner should emit its initial unidentified audio config");
    adapter.handle_audio_command(&command).unwrap();

    wait_for_initial_audio_prep(&mut playback, &mut runner, &mut adapter).unwrap();

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn slow_initial_audio_prep_continues_startup_and_leaves_its_result_to_the_runtime_loop() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-slow-initial-prep");
    let (audio, _control_rx, _event_rx, prep_result_tx) =
        test_service_with_recording_dir(root.join("recordings"));
    let mut adapter = PiHostAdapter::new(
        Some(audio),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        playback_runtime::AudioOutputSet::jack(),
    );
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    crate::runtime_output::wait_for_initial_audio_prep_within(
        &mut playback,
        &mut runner,
        &mut adapter,
        Duration::ZERO,
    )
    .unwrap();

    let late = HostMessage::RuntimeResult {
        result: RuntimeStoreResult::OperationSucceeded {
            operation: playback_runtime::RuntimeOperation::AudioCommand,
            request_id: None,
            revision: Some(0),
        },
    };
    prep_result_tx.send(late.clone()).unwrap();
    assert_eq!(adapter.drain_platform_results(4), vec![late]);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn pi_v1_persisted_startup_sleep_remains_due_after_scheduler_creation() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-startup-sleep");
    let store = root.join("store");
    std::fs::create_dir_all(&store).unwrap();
    let mut payload: serde_json::Value = playback_runtime::pi_default_config();
    payload["runtimeConfig"]["screenSleepSeconds"] = serde_json::json!(10);
    payload["runtimeConfig"]["dimTimerSeconds"] = serde_json::json!(0);
    let documents = playback_runtime::split_system_patch_documents(&payload).unwrap();
    std::fs::write(
        store.join("system.json"),
        serde_json::to_vec(&documents.system).unwrap(),
    )
    .unwrap();
    std::fs::write(
        store.join("default.patch.json"),
        serde_json::to_vec(&documents.patch).unwrap(),
    )
    .unwrap();

    let mut adapter = PiHostAdapter::new(
        None,
        store,
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        playback_runtime::AudioOutputSet::jack(),
    );
    let (mut playback, mut runner) = init_runtime(AudioOptimization::Latency);
    runner.skip_startup_splash();
    initialize_host_state(&mut playback, &mut runner, &mut adapter).unwrap();
    let loaded_config = runner.test_config_payload();
    assert_eq!(loaded_config["runtimeConfig"]["screenSleepSeconds"], 10);
    assert_eq!(loaded_config["runtimeConfig"]["dimTimerSeconds"], 0);

    let sleep_deadline = runner
        .next_timed_display_snapshot_deadline()
        .expect("persisted sleep should have a deadline");
    let scheduler_now = sleep_deadline + Duration::from_secs(11);
    let scheduler = HardwareRuntimeScheduler::new(scheduler_now, playback.last_snapshot_revision());

    assert!(
        scheduler
            .display_snapshot_due(scheduler_now, &runner, &playback)
            .one_shot
    );
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(board_not_orange)]
#[test]
fn pi_prepared_startup_seeds_static_recording_from_the_acknowledged_menu() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-prepared-oled-recording");
    let (audio, control_rx, _event_rx, prep_result_tx) =
        test_service_with_recording_dir(root.join("actual"));
    crate::host_audio_prep::spawn_audio_control_worker(control_rx, audio.clone(), prep_result_tx);
    let mut prepared = prepared_runtime(audio.clone(), &root, None, repository_samples());
    let snapshot = prepared.playback.last_snapshot().unwrap().clone();
    assert!(
        crate::normal_menu::is_normal_menu_snapshot(&snapshot),
        "{snapshot}"
    );
    let worker = render_worker();
    prepared.publish_initial_scene(&worker).unwrap();
    let (physical_revision, physical_pixels) = audio.latest_physical_oled_frame().unwrap();
    assert!(physical_revision > 0);
    assert_eq!(physical_pixels.len(), OLED_FRAME_BYTES);
    assert!(physical_pixels.iter().any(|pixel| *pixel != 0));

    audio.start_recording_audio_oled_from_latest(1).unwrap();
    audio.test_push_recording_samples(&vec![0; 8_820]).unwrap();
    let actual = audio.stop_recording_with_outcome().unwrap().unwrap();
    let (reference, _, _, _) = test_service_with_recording_dir(root.join("reference"));
    reference
        .start_recording_audio_oled_with_seed(
            1,
            Some((physical_revision, physical_pixels.to_vec())),
        )
        .unwrap();
    reference
        .test_push_recording_samples(&vec![0; 8_820])
        .unwrap();
    let expected = reference.stop_recording_with_outcome().unwrap().unwrap();
    let actual_frames = avi_video_payloads(&actual.path);
    let expected_frames = avi_video_payloads(&expected.path);
    let menu_frame_position = actual_frames
        .iter()
        .position(|frame| frame == &expected_frames[0]);
    assert_eq!(menu_frame_position, Some(0), "menu frame position");
    worker.publish_shutdown().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(board_not_orange)]
#[test]
fn pi_prepared_startup_write_failure_keeps_recording_seed_and_ready_marker_absent() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-prepared-oled-failure");
    let marker = root.join("candidate-ready.json");
    let (audio, control_rx, _event_rx, prep_result_tx) =
        test_service_with_recording_dir(root.join("recording"));
    crate::host_audio_prep::spawn_audio_control_worker(control_rx, audio.clone(), prep_result_tx);
    let mut prepared = prepared_runtime(
        audio.clone(),
        &root,
        Some(marker.clone()),
        repository_samples(),
    );
    let worker = render_worker();
    worker.fail_next_startup_oled_write_for_test();

    assert!(prepared.publish_initial_scene(&worker).is_err());

    assert!(audio.latest_physical_oled_frame().is_none());
    assert!(!marker.exists());
    let _ = worker.abort();
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(board_not_orange)]
#[test]
fn a_first_menu_the_oled_cannot_show_aborts_the_render_worker() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-first-menu-failure");
    let (audio, control_rx, _event_rx, prep_result_tx) =
        test_service_with_recording_dir(root.join("recording"));
    crate::host_audio_prep::spawn_audio_control_worker(control_rx, audio.clone(), prep_result_tx);
    let mut prepared = prepared_runtime(audio, &root, None, repository_samples());
    let worker = render_worker();
    worker.fail_next_startup_oled_write_for_test();

    let error = prepared.show_first_menu(&worker).unwrap_err();

    assert!(error.starts_with("initial OLED render failed: "), "{error}");
    assert!(worker.is_terminated());
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(board_not_orange)]
#[test]
fn a_shown_first_menu_keeps_the_render_worker_running() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-first-menu-shown");
    let (audio, control_rx, _event_rx, prep_result_tx) =
        test_service_with_recording_dir(root.join("recording"));
    crate::host_audio_prep::spawn_audio_control_worker(control_rx, audio.clone(), prep_result_tx);
    let mut prepared = prepared_runtime(audio, &root, None, repository_samples());
    let worker = render_worker();

    let revision = prepared.show_first_menu(&worker).unwrap();

    assert_eq!(revision, prepared.playback.last_snapshot_revision());
    assert!(!worker.is_terminated());
    worker.publish_shutdown().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(board_not_orange)]
#[test]
fn pi_startup_presents_missing_samples_over_the_first_menu_frame() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-startup-missing-samples");
    let (audio, control_rx, _event_rx, prep_result_tx) =
        test_service_with_recording_dir(root.join("recording"));
    crate::host_audio_prep::spawn_audio_control_worker(control_rx, audio.clone(), prep_result_tx);
    let samples = root.join("samples");
    std::fs::create_dir_all(&samples).unwrap();
    let mut prepared = prepared_runtime(audio.clone(), &root, None, samples);
    assert!(!prepared.runner.is_canonical_menu_presentation());
    let worker = render_worker();

    prepared.publish_initial_scene(&worker).unwrap();

    assert!(audio.latest_physical_oled_frame().is_some());
    worker.publish_shutdown().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(board_not_orange)]
fn repository_samples() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples")
        .canonicalize()
        .unwrap()
}

#[cfg(board_not_orange)]
fn prepared_runtime(
    audio: crate::audio::AudioService,
    root: &std::path::Path,
    marker: Option<std::path::PathBuf>,
    samples: std::path::PathBuf,
) -> PreparedRuntime {
    let defaults: serde_json::Value = playback_runtime::pi_default_config();
    crate::pi_store_test_support::write_pair(&root.join("store"), &defaults);
    let mut adapter = PiHostAdapter::new(
        Some(audio),
        root.join("store"),
        samples,
        Arc::new(|_| {}),
        false,
        playback_runtime::AudioOutputSet::jack(),
    );
    adapter.set_test_midi_backend([], [], []);
    let (mut playback, mut runner) = init_runtime(AudioOptimization::Latency);
    runner.skip_startup_splash();
    initialize_host_state(&mut playback, &mut runner, &mut adapter).unwrap();
    runner.finish_startup_load();
    crate::runtime_dispatch::dispatch_runtime_message(
        &mut playback,
        &mut runner,
        &mut adapter,
        HostMessage::TransportPulseStep {
            pulses: 0,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(true),
        },
    )
    .unwrap();
    wait_for_initial_audio_prep(&mut playback, &mut runner, &mut adapter).unwrap();
    let (_, midi_rx) = crate::runtime_handoff::channel();
    let (input_tx, input_rx) = crate::runtime_handoff::channel();
    let (_, encoder_rx) = crate::runtime_handoff::channel();
    PreparedRuntime {
        midi_rx,
        input_rx,
        encoder_rx,
        playback,
        runner,
        adapter,
        candidate_readiness: CandidateReadiness::new(marker, "pi-recording-test".into()),
        keyboard: crate::keyboard_capture::KeyboardCapture::spawn(input_tx, false),
        audio_manager: None,
    }
}

#[cfg(board_not_orange)]
fn render_worker() -> RenderWorker {
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    })
}
