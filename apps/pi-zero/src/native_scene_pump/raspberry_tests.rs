use super::*;
use crate::hardware_runtime_scheduler::{HardwareRuntimeScheduler, PLAYBACK_TICK, SNAPSHOT_TICK};
use crate::host_adapter::PiHostAdapter;
use crate::render::HardwareRenderTargets;
use crate::render_loop::RenderWorker;
use playback_runtime::{
    HostMessage, NativeRunner, NativeRunnerConfig, PlaybackRuntime, RunnerMessage, RuntimeConfig,
    UsbDataRole,
};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn worker() -> RenderWorker {
    worker_with_recording(None)
}

pub(super) fn worker_with_recording(audio: Option<crate::audio::AudioService>) -> RenderWorker {
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    let (revision, pixels) = worker
        .publish_initial_native_scene(
            crate::render_loop::test_scenes::test_scene(),
            Default::default(),
            None,
        )
        .unwrap();
    if let Some(audio) = audio {
        audio
            .submit_accepted_oled_frame_shared(revision, pixels)
            .unwrap();
        worker.set_recording_audio(audio);
    }
    worker
}

#[test]
fn failed_initial_oled_write_leaves_no_startup_recording_seed() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-failed-startup-oled");
    let (audio, _, _, _) = crate::audio::test_service_with_recording_dir(root.clone());
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    worker.fail_next_startup_oled_write_for_test();
    assert!(worker
        .publish_initial_native_scene(
            crate::render_loop::test_scenes::test_scene(),
            Default::default(),
            None,
        )
        .is_err());
    assert!(audio.latest_physical_oled_frame().is_none());
    worker.publish_shutdown().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

fn adapter(root: &std::path::Path, audio: Option<crate::audio::AudioService>) -> PiHostAdapter {
    PiHostAdapter::new_with_data_role(
        audio,
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        playback_runtime::AudioOutputSet::jack(),
        UsbDataRole::Gadget,
    )
}

pub(super) fn playing_runner(adapter: &mut PiHostAdapter) -> (PlaybackRuntime, NativeRunner) {
    let mut payload: serde_json::Value = playback_runtime::pi_default_config();
    // The 500 ms advance below is one beat at 120 BPM.
    payload["runtimeConfig"]["transport"]["bpm"] = serde_json::json!(120);
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.skip_startup_splash();
    runner.test_set_display_time(Instant::now());
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    playback
        .dispatch_runner_messages(
            runner.messages_with_snapshot().unwrap(),
            &mut runner,
            adapter,
        )
        .unwrap();
    playback
        .dispatch_host_message_music_first(
            HostMessage::DeviceInput {
                input: serde_json::json!({"type":"button_s","pressed":true}),
                request_snapshot: Some(true),
            },
            &mut runner,
            adapter,
        )
        .unwrap();
    playback
        .advance_duration_music_first_with_output(Duration::from_millis(500), &mut runner, adapter)
        .unwrap();
    (playback, runner)
}

#[test]
fn held_worker_does_not_recapture_in_flight_generation_and_submits_new_expiry() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-scene-pump");
    let mut adapter = adapter(&root, None);
    let (mut playback, mut runner) = playing_runner(&mut adapter);
    let worker = worker();
    let (entered, release) = worker.block_next_native_scene_for_test();
    let start = Instant::now();
    let mut scheduler = HardwareRuntimeScheduler::new(start, playback.last_snapshot_revision());
    let mut pump = NativeScenePump::new(start - SNAPSHOT_TICK);
    let initial_generation = runner.pending_display_scene_generation().unwrap();
    let first_capture = pump
        .submit(
            start,
            DisplaySnapshotDue::default(),
            &playback,
            &mut runner,
            &mut adapter,
            &worker,
        )
        .unwrap();
    scheduler.record_native_scene_capture(first_capture, playback.last_snapshot_revision());
    entered
        .recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD)
        .expect("render gate entered");
    assert_eq!(pump.capture_count, 1);
    assert_eq!(
        runner.pending_display_scene_generation(),
        Some(initial_generation)
    );

    let _toast_output = playback
        .dispatch_host_message_music_first(
            HostMessage::RuntimeResult {
                result: playback_runtime::RuntimeStoreResult::RecordingStatus {
                    ok: true,
                    message: "a scrolling recording status toast used to refresh from JSON".into(),
                    active: false,
                },
            },
            &mut runner,
            &mut adapter,
        )
        .unwrap();

    let refresh_due =
        scheduler.display_snapshot_due(first_capture + SNAPSHOT_TICK, &runner, &playback);
    assert!(refresh_due.continuous);
    assert!(pump
        .submit(
            first_capture + SNAPSHOT_TICK,
            refresh_due,
            &playback,
            &mut runner,
            &mut adapter,
            &worker,
        )
        .is_none());
    assert_eq!(pump.capture_count, 1);

    assert!(scheduler
        .next_runtime_advance(start, &playback, None)
        .is_none());
    let advance = scheduler
        .next_runtime_advance(start + PLAYBACK_TICK, &playback, None)
        .unwrap();
    assert!(!advance.request_snapshot);
    let output = playback
        .advance_duration_music_first_with_output(advance.elapsed, &mut runner, &mut adapter)
        .unwrap();
    assert!(!output
        .messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::Snapshot { .. })));
    assert!(
        scheduler
            .display_snapshot_due(first_capture + SNAPSHOT_TICK, &runner, &playback)
            .continuous
    );
    let scheduler_now = start + PLAYBACK_TICK;
    scheduler.record_runtime_advance_complete(scheduler_now, &playback, None);
    assert!(!scheduler
        .sleep_duration(scheduler_now, &playback, &runner)
        .is_zero());

    let display_moves_at = first_capture + Duration::from_millis(100);
    std::thread::sleep(display_moves_at.saturating_duration_since(Instant::now()));
    runner.test_set_display_time(Instant::now());
    let newer_generation = runner.pending_display_scene_generation().unwrap();
    assert!(newer_generation > initial_generation);
    let expiry_due = scheduler.display_snapshot_due(Instant::now(), &runner, &playback);
    assert!(expiry_due.any());
    let newer_capture = pump
        .submit(
            Instant::now(),
            expiry_due,
            &playback,
            &mut runner,
            &mut adapter,
            &worker,
        )
        .unwrap();
    scheduler.record_native_scene_capture(newer_capture, playback.last_snapshot_revision());
    assert_eq!(pump.capture_count, 2);
    release.send(()).unwrap();

    let hung_at = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while runner.display_scene_pending() {
        assert!(
            Instant::now() < hung_at,
            "the expiry scene was never acknowledged"
        );
        pump.poll(&mut runner);
        std::thread::sleep(Duration::from_millis(1));
    }

    let periodic_at = newer_capture + SNAPSHOT_TICK;
    std::thread::sleep(periodic_at.saturating_duration_since(Instant::now()));
    let refresh_due = scheduler.display_snapshot_due(Instant::now(), &runner, &playback);
    assert!(refresh_due.continuous);
    let refresh_capture = pump
        .submit(
            Instant::now(),
            refresh_due,
            &playback,
            &mut runner,
            &mut adapter,
            &worker,
        )
        .unwrap();
    scheduler.record_native_scene_capture(refresh_capture, playback.last_snapshot_revision());
    assert_eq!(pump.capture_count, 3);
    let hung_at = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while pump.generation.is_some() {
        assert!(
            Instant::now() < hung_at,
            "the refresh scene was never acknowledged"
        );
        pump.poll(&mut runner);
        std::thread::sleep(Duration::from_millis(1));
    }
    worker.publish_shutdown().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn rejected_queue_submission_keeps_the_bounded_capture_retry() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-scene-pump-retry");
    let mut adapter = adapter(&root, None);
    let (_playback, mut runner) = playing_runner(&mut adapter);
    let (seesaw_tx, _seesaw_rx) = mpsc::channel();
    let worker = RenderWorker::spawn_for_test(HardwareRenderTargets {
        oled: crate::render::test_oled_output::fake_oled_output(),
        seesaw_tx,
        oled_handoff: None,
        hdmi: crate::render::hdmi::HdmiFramebuffer::new(),
    });
    let start = Instant::now();
    let mut pump = NativeScenePump::new(start - SNAPSHOT_TICK);
    assert!(pump
        .submit(
            start,
            DisplaySnapshotDue::default(),
            &_playback,
            &mut runner,
            &mut adapter,
            &worker,
        )
        .is_some());
    assert!(pump.generation.is_none());
    assert_eq!(pump.capture_count, 1);
    assert!(pump
        .submit(
            start + SNAPSHOT_TICK - Duration::from_nanos(1),
            DisplaySnapshotDue::default(),
            &_playback,
            &mut runner,
            &mut adapter,
            &worker,
        )
        .is_none());
    assert_eq!(pump.capture_count, 1);
    let retry_at = pump.last_submission + SNAPSHOT_TICK;
    assert!(pump
        .submit(
            retry_at,
            DisplaySnapshotDue::default(),
            &_playback,
            &mut runner,
            &mut adapter,
            &worker,
        )
        .is_some());
    assert_eq!(pump.capture_count, 2);
    worker.abort().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(test)]
mod recording_tests;
#[cfg(test)]
mod stopped_animation_tests;
