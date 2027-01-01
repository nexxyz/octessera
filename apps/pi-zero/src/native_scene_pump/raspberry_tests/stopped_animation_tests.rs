use super::{adapter, worker};
use crate::hardware_runtime_scheduler::{HardwareRuntimeScheduler, SNAPSHOT_TICK};
use crate::host_adapter::PiHostAdapter;
use crate::render_loop::RenderWorker;
use crate::runtime_loop::{maybe_advance_runtime, BoardLoop, LoopState};
use playback_runtime::{HostMessage, NativeRunner, NativeRunnerConfig, PlaybackRuntime};
use std::time::{Duration, Instant};

struct IdleBoard;

impl BoardLoop for IdleBoard {
    fn service_audio(
        &mut self,
        _playback: &mut PlaybackRuntime,
        _runner: &mut NativeRunner,
        _adapter: &mut PiHostAdapter,
    ) -> Result<(), String> {
        Ok(())
    }

    fn handle_power_request(
        &mut self,
        _playback: &mut PlaybackRuntime,
        _runner: &mut NativeRunner,
        _adapter: &mut PiHostAdapter,
        _render_worker: &RenderWorker,
    ) -> bool {
        false
    }
}

#[test]
fn stopped_animation_steps_reach_the_oled_as_scene_captures_without_runtime_snapshots() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-stopped-animation");
    let mut adapter = adapter(&root, None);
    let payload: serde_json::Value = playback_runtime::pi_default_config();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.skip_startup_splash();
    let mut playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig::default());
    playback
        .dispatch_runner_messages(
            runner.messages_with_snapshot().unwrap(),
            &mut runner,
            &mut adapter,
        )
        .unwrap();
    let worker = worker();
    let presented = playback.last_snapshot_revision();
    let mut state = LoopState::new(HardwareRuntimeScheduler::new(Instant::now(), presented));

    while playback.last_snapshot_revision() == presented
        || state.scheduler.snapshot_unpresented(&playback)
    {
        advance(
            &mut state,
            &mut playback,
            &mut runner,
            &mut adapter,
            &worker,
        );
    }

    let input_at = Instant::now();
    crate::runtime_dispatch::dispatch(
        &mut playback,
        &mut runner,
        &mut adapter,
        HostMessage::DeviceInput {
            input: serde_json::json!({"type": "encoder_turn", "id": "main", "delta": 1}),
            request_snapshot: None,
        },
    )
    .unwrap();
    assert!(
        playback.last_snapshot().unwrap()["oledAnimation"]["body"]["kind"] == "select",
        "the select move animates"
    );
    let snapshot_revision = playback.last_snapshot_revision();
    let raster_revision = playback.oled_frame_revision();
    let captures = state.native_scenes.capture_count;

    let hung_at = input_at + crate::test_hang_guard::TEST_HANG_GUARD;
    let mut first_capture_at = None;
    while first_capture_at.is_none() || input_at.elapsed() < Duration::from_millis(400) {
        assert!(Instant::now() < hung_at, "the move never reached the OLED");
        advance(
            &mut state,
            &mut playback,
            &mut runner,
            &mut adapter,
            &worker,
        );
        if first_capture_at.is_none() && state.native_scenes.capture_count > captures {
            first_capture_at = Some(Instant::now());
            assert_eq!(playback.last_snapshot_revision(), snapshot_revision);
            assert_eq!(playback.oled_frame_revision(), raster_revision);
        }
    }

    assert_eq!(playback.last_snapshot_revision(), snapshot_revision);
    assert_eq!(playback.oled_frame_revision(), raster_revision);
    let first_capture_at = first_capture_at.unwrap();
    if first_capture_at.duration_since(input_at) < Duration::from_millis(30) {
        assert!(
            state.native_scenes.capture_count >= captures + 2,
            "the animation steps after the first capture are captured too"
        );
    }
    worker.abort().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_long_layer_toast_scrolls_on_the_oled_while_stopped() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-stopped-toast-scroll");
    let mut adapter = adapter(&root, None);
    let mut payload: serde_json::Value = playback_runtime::pi_default_config();
    payload["runtimeConfig"]["layers"][1]["autoName"] = false.into();
    payload["runtimeConfig"]["layers"][1]["name"] = "slowly wandering sequencer".into();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    runner.skip_startup_splash();
    let mut playback = PlaybackRuntime::new(playback_runtime::RuntimeConfig::default());
    playback
        .dispatch_runner_messages(
            runner.messages_with_snapshot().unwrap(),
            &mut runner,
            &mut adapter,
        )
        .unwrap();
    let worker = worker();
    let mut state = LoopState::new(HardwareRuntimeScheduler::new(
        Instant::now(),
        playback.last_snapshot_revision(),
    ));
    let settle_until = Instant::now() + Duration::from_millis(200);
    while Instant::now() < settle_until {
        advance(
            &mut state,
            &mut playback,
            &mut runner,
            &mut adapter,
            &worker,
        );
    }

    runner.test_set_display_time(Instant::now());
    for input in [
        serde_json::json!({"type": "button_fn", "pressed": true}),
        serde_json::json!({"type": "grid_press", "x": 0, "y": 1}),
        serde_json::json!({"type": "grid_release", "x": 0, "y": 1}),
        serde_json::json!({"type": "button_fn", "pressed": false}),
    ] {
        crate::runtime_dispatch::dispatch(
            &mut playback,
            &mut runner,
            &mut adapter,
            HostMessage::DeviceInput {
                input,
                request_snapshot: None,
            },
        )
        .unwrap();
    }
    let first_window = shown_toast(&playback);
    assert!(!first_window.is_empty(), "the layer switch shows its toast");
    let mut scroll_captures = 0;
    let mut scrolled_windows = std::collections::HashSet::new();
    let mut captures = state.native_scenes.capture_count;
    let hung_at = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    let mut stepped_at = Instant::now();
    while scroll_captures < 4 && !shown_toast(&playback).is_empty() {
        assert!(Instant::now() < hung_at, "the toast neither moved nor went");
        if state.native_scenes.generation.is_none() && stepped_at.elapsed() >= SNAPSHOT_TICK {
            stepped_at = Instant::now();
            runner.test_advance_display_time(SNAPSHOT_TICK);
        }
        advance(
            &mut state,
            &mut playback,
            &mut runner,
            &mut adapter,
            &worker,
        );
        if state.native_scenes.capture_count > captures {
            captures = state.native_scenes.capture_count;
            let window = shown_toast(&playback);
            if !window.is_empty() && window != first_window {
                scroll_captures += 1;
                scrolled_windows.insert(window);
            }
        }
    }

    assert!(
        scroll_captures >= 4,
        "the scroll steps after the start pause reach the OLED: {scroll_captures}"
    );
    assert!(
        scrolled_windows.len() >= 2,
        "the OLED shows the toast moving: {scrolled_windows:?}"
    );
    worker.abort().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

fn shown_toast(playback: &PlaybackRuntime) -> String {
    playback.last_snapshot().unwrap()["display"]["toast"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn advance(
    state: &mut LoopState,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
    worker: &RenderWorker,
) {
    assert!(!maybe_advance_runtime(
        state,
        playback,
        runner,
        adapter,
        worker,
        &mut IdleBoard,
    ));
    std::thread::sleep(Duration::from_millis(1));
}
