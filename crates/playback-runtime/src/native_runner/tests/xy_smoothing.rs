use super::*;
use std::time::{Duration, Instant};

fn volume_binding(step: f64) -> NativeParamBinding {
    number_binding("instruments.0.mixer.volume", "Volume", 0.0, 100.0, step)
}

fn runner_with_xy() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.x_binding = Some(volume_binding(1.0));
    runner.xy.y_binding = Some(volume_binding(1.0));
    runner
}

#[test]
pub(crate) fn xy_smoothing_defaults_persists_in_config_and_patch_payloads() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert_eq!(runner.xy.smoothing_ms, 80);
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["xy"]["smoothingMs"],
        80
    );
    assert_eq!(
        runner.patch_payload().unwrap()["runtimeConfig"]["xy"]["smoothingMs"],
        80
    );

    assert!(runner.menu.focus_item_key("play.xy.smoothingMs"));
    runner.menu.state.editing = true;
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 2, "id": "main" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_eq!(
        runner.xy.smoothing_ms, 82,
        "fine time steps are 1 ms below 100 ms"
    );

    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["xy"]["smoothingMs"] = json!(120);
    runner.apply_config_payload(payload).unwrap();
    assert_eq!(runner.xy.smoothing_ms, 120);
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["xy"]["smoothingMs"],
        120
    );

    let mut invalid = runner.config_payload();
    invalid["runtimeConfig"]["xy"]["smoothingMs"] = json!(5001);
    assert!(runner.apply_config_payload(invalid).is_err());
    let mut curved = runner.config_payload();
    curved["runtimeConfig"]["xy"]["smoothingMs"] = json!(3750);
    runner.apply_config_payload(curved).unwrap();
    assert_eq!(runner.xy.smoothing_ms, 3750);
}

#[test]
pub(crate) fn xy_smoothing_off_jumps_before_target_conversion() {
    let mut runner = runner_with_xy();
    runner.xy.y_binding = None;
    runner.xy.smoothing_ms = 0;
    runner.instruments[0].volume = 0;
    let now = Instant::now();

    runner.handle_play_xy_press_at(7, 0, now);

    assert_eq!(runner.xy.touch.display_x, 1.0);
    assert_eq!(runner.xy.touch.display_y, 0.0);
    assert_eq!(runner.xy.touch.x, 1.0);
    assert_eq!(runner.xy.touch.y, 0.0);
    assert_eq!(runner.instruments[0].volume, 100);
}

#[test]
pub(crate) fn xy_smoothing_uses_elapsed_time_and_stays_monotonic() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = 100;
    let start = Instant::now();

    runner.handle_play_xy_press_at(7, 7, start);
    assert_eq!(runner.xy.touch.x, 0.5);
    assert_eq!(runner.xy.touch.y, 0.5);

    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(25))
        .unwrap();
    assert!((runner.xy.touch.x - 0.625).abs() < 0.0001);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(50))
        .unwrap();
    assert!((runner.xy.touch.x - 0.75).abs() < 0.0001);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(100))
        .unwrap();
    assert_eq!(runner.xy.touch.x, 1.0);
    assert!(runner.xy.x_glide.is_none());
}

#[test]
pub(crate) fn xy_smoothing_axes_glide_independently() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = 100;
    let start = Instant::now();

    runner.handle_play_xy_press_at(7, 0, start);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(50))
        .unwrap();

    assert!((runner.xy.touch.x - 0.75).abs() < 0.0001);
    assert!((runner.xy.touch.y - 0.25).abs() < 0.0001);
}

#[test]
pub(crate) fn xy_smoothing_retargets_from_current_mapped_value() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = 100;
    let start = Instant::now();

    runner.handle_play_xy_press_at(7, 0, start);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(40))
        .unwrap();
    assert!((runner.xy.touch.x - 0.7).abs() < 0.0001);

    runner.handle_play_xy_press_at(0, 0, start + Duration::from_millis(40));
    assert!((runner.xy.touch.x - 0.7).abs() < 0.0001);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(90))
        .unwrap();
    assert!((runner.xy.touch.x - 0.35).abs() < 0.0001);
}

#[test]
pub(crate) fn xy_smoothing_duration_change_advances_old_glide_before_retargeting() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = 100;
    let start = Instant::now();

    runner.handle_play_xy_press_at(7, 7, start);
    assert!((runner.xy.touch.x - 0.5).abs() < 0.0001);
    let changed_at = start + Duration::from_millis(40);
    runner.set_xy_smoothing_ms_at(200, changed_at);

    assert!((runner.xy.touch.x - 0.7).abs() < 0.0001);
    let replacement = runner.xy.x_glide.as_ref().unwrap();
    assert!((replacement.from - 0.7).abs() < 0.0001);
    assert_eq!(replacement.target, 1.0);
    assert_eq!(replacement.duration, Duration::from_millis(200));
    runner
        .advance_xy_smoothing_at(changed_at + Duration::from_millis(100))
        .unwrap();
    assert!((runner.xy.touch.x - 0.85).abs() < 0.0001);
}

#[test]
pub(crate) fn xy_smoothing_physical_menu_change_rebases_old_glide() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = crate::native_menu::XY_GLIDE_MAX_MS.unsigned_abs() as u16;
    runner.handle_play_xy_press_at(7, 7, Instant::now());
    let old_glide = runner.xy.x_glide.clone().unwrap();

    assert!(runner.menu.focus_item_key("play.xy.smoothingMs"));
    runner.menu.state.editing = true;
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 12, "id": "main" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );

    assert_eq!(runner.xy.smoothing_ms, 92);
    let replacement = runner.xy.x_glide.as_ref().unwrap();
    assert_eq!(replacement.duration, Duration::from_millis(92));
    assert_eq!(replacement.target, old_glide.target);
    assert!(replacement.started_at >= old_glide.started_at);
    assert!(replacement.from >= old_glide.from && replacement.from < old_glide.target);
}

#[test]
pub(crate) fn xy_smoothing_config_replacement_rebases_from_old_duration() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = 500;
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["xy"]["smoothingMs"] = json!(200);
    let start = Instant::now() - Duration::from_millis(100);
    runner.handle_play_xy_press_at(7, 7, start);
    let old_glide = runner.xy.x_glide.clone().unwrap();
    let before = runner.xy.touch.x;

    runner.apply_config_payload(payload).unwrap();
    let after = Instant::now();

    assert_eq!(runner.xy.smoothing_ms, 200);
    assert!(runner.xy.touch.x >= before);
    if let Some(replacement) = runner.xy.x_glide.as_ref() {
        let elapsed = replacement
            .started_at
            .saturating_duration_since(old_glide.started_at);
        let progress = (elapsed.as_secs_f32() / old_glide.duration.as_secs_f32()).clamp(0.0, 1.0);
        let expected_from = old_glide.from + (old_glide.target - old_glide.from) * progress;
        assert_eq!(replacement.duration, Duration::from_millis(200));
        assert_eq!(replacement.target, old_glide.target);
        assert!((replacement.from - expected_from).abs() < 0.0001);
    } else {
        assert_eq!(runner.xy.touch.x, old_glide.target);
        assert!(after.saturating_duration_since(old_glide.started_at) >= old_glide.duration);
    }
}

#[test]
pub(crate) fn xy_smoothing_happens_before_target_step_conversion() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = 100;
    runner.xy.x_binding = Some(volume_binding(10.0));
    runner.instruments[0].volume = 0;
    let start = Instant::now();

    runner.handle_play_xy_press_at(7, 0, start);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(50))
        .unwrap();

    assert!((runner.xy.touch.x - 0.75).abs() < 0.0001);
    assert_eq!(runner.instruments[0].volume, 80);
}

#[test]
pub(crate) fn xy_inversion_retargets_only_mapped_axis() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = 100;
    let start = Instant::now();

    runner.handle_play_xy_press_at(0, 7, start);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(50))
        .unwrap();
    runner.xy.invert_x = true;
    let unaffected_deadline = runner
        .xy
        .y_glide
        .as_ref()
        .map(|glide| glide.started_at + glide.duration)
        .expect("Y glide should be active before X inversion");
    let _ = runner.resample_xy_runtime_sources_at(start + Duration::from_millis(50), false);

    assert_eq!(runner.xy.touch.display_x, 0.0);
    assert!((runner.xy.touch.x - 0.25).abs() < 0.0001);
    assert!((runner.xy.touch.y - 0.75).abs() < 0.0001);
    assert_eq!(
        runner
            .xy
            .y_glide
            .as_ref()
            .map(|glide| glide.started_at + glide.duration),
        Some(unaffected_deadline)
    );
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(100))
        .unwrap();
    assert!((runner.xy.touch.x - 0.625).abs() < 0.0001);
    assert_eq!(runner.xy.touch.y, 1.0);
    assert!(runner.xy.y_glide.is_none());
}

#[test]
pub(crate) fn xy_sample_hold_finishes_an_in_progress_glide() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = 100;
    runner.xy.release = "sample-hold".into();
    let start = Instant::now();

    runner.handle_play_xy_press_at(7, 7, start);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(40))
        .unwrap();
    assert!(runner.xy.x_glide.is_some());
    runner.handle_play_xy_release_at(start + Duration::from_millis(40));
    assert!(!runner.xy.touch.active);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(100))
        .unwrap();

    assert_eq!(runner.xy.touch.x, 1.0);
    assert_eq!(runner.xy.touch.y, 1.0);
    assert!(runner.xy.x_glide.is_none());
    assert!(runner.xy.y_glide.is_none());
}

#[test]
pub(crate) fn xy_smoothing_quantized_steps_dirty_only_changed_persistent_values() {
    let mut runner = runner_with_xy();
    runner.xy.smoothing_ms = 100;
    runner.xy.x_binding = Some(volume_binding(10.0));
    runner.xy.y_binding = None;
    runner.instruments[0].volume = 0;
    runner.auto_save_default = true;
    runner.config_revision = 0;
    runner.dirty_revision = None;
    runner.fast_autosave_marks = 0;
    runner.pending.pending_autosave_payload_due_at = None;
    let start = Instant::now();

    runner.handle_play_xy_press_at(7, 0, start);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(50))
        .unwrap();
    let first_step_marks = runner.fast_autosave_marks;
    assert!(first_step_marks > 0);
    assert_eq!(runner.instruments[0].volume, 80);

    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(51))
        .unwrap();
    assert_eq!(runner.instruments[0].volume, 80);
    assert_eq!(runner.fast_autosave_marks, first_step_marks);

    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(100))
        .unwrap();
    assert!(runner.fast_autosave_marks > first_step_marks);
    assert_eq!(runner.instruments[0].volume, 100);

    runner.make_deferred_work_due_now();
    let messages = runner.flush_deferred_menu_apply().unwrap();
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveDefault { payload, .. }
                    if payload["runtimeConfig"]["instruments"][0]["mixer"]["volume"] == 100
            ))
    )));
}

#[test]
pub(crate) fn xy_reset_center_moves_marker_now_and_glides_mapped_axes() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.smoothing_ms = 100;
    runner.xy.release = "reset-center".into();
    let start = Instant::now();

    runner.handle_play_xy_press_at(7, 7, start);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(100))
        .unwrap();
    runner.handle_play_xy_release_at(start + Duration::from_millis(100));
    assert_eq!(runner.xy.touch.display_x, 0.5);
    assert_eq!(runner.xy.touch.display_y, 0.5);
    assert_eq!(runner.xy.touch.x, 1.0);
    assert_eq!(runner.xy.touch.y, 1.0);

    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(150))
        .unwrap();
    assert_eq!(runner.xy.touch.x, 0.75);
    assert_eq!(runner.xy.touch.y, 0.75);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(200))
        .unwrap();
    assert_eq!(runner.xy.touch.x, 0.5);
    assert_eq!(runner.xy.touch.y, 0.5);

    runner.xy.smoothing_ms = 0;
    runner.handle_play_xy_press_at(7, 7, start + Duration::from_millis(100));
    runner.handle_play_xy_release_at(start + Duration::from_millis(100));
    assert_eq!(runner.xy.touch.x, 0.5);
    assert_eq!(runner.xy.touch.y, 0.5);
}

#[test]
pub(crate) fn a_menu_edit_during_a_glide_keeps_the_key_until_the_next_press() {
    let mut runner = runner_with_xy();
    runner.xy.y_binding = None;
    runner.xy.smoothing_ms = 200;
    runner.instruments[0].volume = 0;
    let start = Instant::now();
    runner.handle_play_xy_press_at(7, 0, start);
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(50))
        .unwrap();
    assert!(runner.instruments[0].volume > 0);

    runner
        .menu
        .set_number_value_for_key("instruments.0.mixer.volume", 40);
    runner
        .apply_or_schedule_menu_key("instruments.0.mixer.volume")
        .unwrap();
    assert_eq!(runner.instruments[0].volume, 40);
    for ms in [100, 150, 250] {
        runner
            .advance_xy_smoothing_at(start + Duration::from_millis(ms))
            .unwrap();
        assert_eq!(runner.instruments[0].volume, 40, "the glide at {ms} ms");
    }

    runner.handle_play_xy_press_at(0, 0, start + Duration::from_millis(300));
    runner
        .advance_xy_smoothing_at(start + Duration::from_millis(600))
        .unwrap();
    assert_eq!(runner.instruments[0].volume, 0, "a new press takes it back");
}

#[test]
pub(crate) fn a_glide_edit_retimes_xy_without_taking_its_key_back() {
    let mut runner = runner_with_xy();
    runner.xy.y_binding = None;
    runner.xy.smoothing_ms = 0;
    runner.instruments[0].volume = 0;
    let start = Instant::now();
    runner.handle_play_xy_press_at(7, 0, start);
    assert_eq!(runner.instruments[0].volume, 100);
    runner
        .menu
        .set_number_value_for_key("instruments.0.mixer.volume", 40);
    runner
        .apply_or_schedule_menu_key("instruments.0.mixer.volume")
        .unwrap();
    assert_eq!(runner.instruments[0].volume, 40);

    runner
        .menu
        .set_number_value_for_key("play.xy.smoothingMs", 120);
    runner
        .apply_or_schedule_menu_key("play.xy.smoothingMs")
        .unwrap();
    assert_eq!(runner.xy.smoothing_ms, 120);
    assert_eq!(
        runner.instruments[0].volume, 40,
        "the Glide edit keeps the edit"
    );
    assert!(!runner
        .modulation_process
        .has_source(crate::native_runner::modulation::source::ModulationSourceId::play_x()));
}

/// Glide is for smooth settings: a page, a choice, a switch and a number that only steps take the
/// tapped value with the tap and the center's with the release, and pass nothing in between.
#[test]
fn only_a_smooth_setting_glides() {
    for (key, glides) in [
        ("layers.0.build.sequencer.pageX", false),
        ("layers.0.link.x.velocity.enabled", false),
        ("instruments.0.maxVoices", false),
        ("instruments.0.type", false),
        ("instruments.0.mixer.volume", true),
    ] {
        let value = |glide: u16, release: bool| {
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            select_behavior(&mut runner, "sequencer");
            runner
                .apply_layer_behavior_config_deltas(0, &[("pagesX".into(), json!(4))])
                .unwrap();
            runner.rebuild_menu();
            super::in_place_menu_actions::press_key(&mut runner, &format!("xy:x.{key}"));
            assert_eq!(runner.xy.x_binding.as_ref().unwrap().key, key);
            runner.xy.smoothing_ms = glide;
            runner.xy.release = "reset-center".into();
            runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
            let shown = |runner: &NativeRunner| {
                let number = runner.menu.number_for_key(key);
                let value = runner.menu.value_for_key(key);
                value.or_else(|| Some(number?.to_string())).unwrap()
            };
            let before = shown(&runner);
            let grid = |runner: &mut NativeRunner, kind: &str| {
                device_input(runner, json!({ "type": kind, "x": 7, "y": 0 }));
                runner.catch_up_menu();
                shown(runner)
            };
            let tapped = grid(&mut runner, "grid_press");
            assert!(glides || tapped != before, "{key}");
            match release {
                true => grid(&mut runner, "grid_release"),
                false => tapped,
            }
        };
        for release in [false, true].into_iter().take(if glides { 1 } else { 2 }) {
            let max = crate::native_menu::XY_GLIDE_MAX_MS.unsigned_abs() as u16;
            let [glided, jumped] = [max, 0].map(|glide| value(glide, release));
            assert_eq!(
                glided != jumped,
                glides,
                "{key}, release {release}: {glided}"
            );
        }
    }
}
