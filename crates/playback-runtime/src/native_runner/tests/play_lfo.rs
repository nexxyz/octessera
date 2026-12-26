use super::in_place_menu_actions::press_key;
use super::*;

fn press(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    let mut messages = device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    messages.extend(device_input(
        runner,
        json!({ "type": "grid_release", "x": x, "y": y }),
    ));
    messages
}

fn shift_press(runner: &mut NativeRunner, x: usize, y: usize) {
    let _ = device_input(runner, json!({ "type": "button_shift", "pressed": true }));
    let _ = press(runner, x, y);
    let _ = device_input(runner, json!({ "type": "button_shift", "pressed": false }));
}

/// L1 wobbles I1's volume over a bar; L2 has no target.
fn lfo_runner() -> NativeRunner {
    let mut source = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    source.link_lfos[0].enabled = true;
    source.link_lfos[0].period = "1/1".into();
    source.link_lfos[0].target = Some(number_binding(
        "instruments.0.mixer.volume",
        "Volume",
        0.0,
        100.0,
        1.0,
    ));
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(source.config_payload())
        .unwrap();
    assert!(runner.link_lfos[0].target.is_some());
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let opened = press(&mut runner, GRID_WIDTH - 1, 4);
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Lfo));
    assert_eq!(snapshot_from(&opened)["display"]["toast"], "LFO");
    runner
}

fn toast(runner: &NativeRunner) -> String {
    runner
        .display
        .toast
        .as_ref()
        .map(|toast| toast.message.clone())
        .unwrap_or_default()
}

fn tile(runner: &NativeRunner, x: usize, y: usize) -> Value {
    led_tiles(&runner.snapshot().unwrap())[display_index(x, y)].clone()
}

#[test]
fn column_zero_toggles_an_lfo_or_says_it_has_no_target() {
    let mut runner = lfo_runner();

    let _ = press(&mut runner, 0, 0);
    assert_eq!(toast(&runner), "LFO1 off");
    assert!(!runner.link_lfos[0].enabled);
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["linkLfos"][0]["enabled"],
        false
    );
    assert_eq!(
        tile(&runner, 0, 0),
        led_rgb(dim_rgb(platform_core::palette::GRAY, 6))
    );
    let _ = press(&mut runner, 0, 0);
    assert_eq!(toast(&runner), "LFO1 on");
    assert!(runner.link_lfos[0].enabled);

    let _ = press(&mut runner, 0, 1);
    assert_eq!(toast(&runner), "LFO2: No binding");
    assert!(!runner.link_lfos[1].enabled);
    assert_eq!(tile(&runner, 0, 1), led_rgb(platform_core::palette::BLACK));
}

/// The menu Enabled row of a target-less LFO answers as its page tile and every unbound control
/// do: it stays off and toasts No binding.
#[test]
fn the_menu_enabled_row_of_an_lfo_without_a_target_stays_off_and_says_no_binding() {
    let mut runner = lfo_runner();
    let key = "linkLfos.1.enabled";
    assert!(runner.menu.set_bool_value_for_key(key, true));
    runner.apply_or_schedule_menu_key(key).unwrap();
    assert_eq!(toast(&runner), "LFO2: No binding");
    assert!(!runner.link_lfos[1].enabled);
    assert_eq!(runner.menu.value_for_key(key).as_deref(), Some("false"));
}

/// An XY pad with neither axis bound says so, like an unbound fader; its marker still follows.
#[test]
fn an_xy_press_with_no_axis_bound_says_no_binding() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.x_binding = None;
    runner.xy.y_binding = None;
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    let _ = press(&mut runner, 3, 3);
    assert_eq!(toast(&runner), "XY: No binding");
}

#[test]
fn column_zero_follows_the_lfo_value() {
    let mut runner = lfo_runner();
    runner.transport.transport = RuntimeTransportState::Playing;
    let middle = tile(&runner, 0, 0);
    internal_pulses(&mut runner, 24);
    assert_eq!(tile(&runner, 0, 0), led_rgb(platform_core::palette::GREEN));
    internal_pulses(&mut runner, 48);
    assert_eq!(
        tile(&runner, 0, 0),
        led_rgb(dim_rgb(platform_core::palette::GREEN, 8))
    );
    internal_pulses(&mut runner, 24);
    assert_eq!(tile(&runner, 0, 0), middle);
}

#[test]
fn an_lfo_switched_off_for_three_bars_comes_back_in_phrase() {
    let mut runner = lfo_runner();
    runner.transport.transport = RuntimeTransportState::Playing;
    internal_pulses(&mut runner, 24);
    let _ = press(&mut runner, 0, 0);
    assert!(!runner.link_lfos[0].enabled);

    internal_pulses(&mut runner, 3 * 96 + 10);
    let _ = runner.outbox.drain_audio_commands();
    let _ = press(&mut runner, 0, 0);

    assert!(runner.link_lfos[0].enabled);
    assert_eq!(runner.link_lfos[0].phase_pulses, (24 + 3 * 96 + 10) % 96);
    let mut free_running = lfo_runner();
    free_running.transport.transport = RuntimeTransportState::Playing;
    internal_pulses(&mut free_running, 24 + 3 * 96 + 10);
    assert_eq!(
        runner.link_lfos[0].phase_pulses,
        free_running.link_lfos[0].phase_pulses
    );
    assert_eq!(tile(&runner, 0, 0), tile(&free_running, 0, 0));
}

#[test]
fn period_tiles_set_the_period_and_a_second_press_toggles_triplet() {
    let mut runner = lfo_runner();
    assert_eq!(tile(&runner, 4, 0), led_rgb(platform_core::palette::GREEN));

    let _ = press(&mut runner, 2, 0);
    assert_eq!(toast(&runner), "LFO1 period 1/4");
    assert_eq!(runner.link_lfos[0].period, "1/4");
    let _ = press(&mut runner, 2, 0);
    assert_eq!(toast(&runner), "LFO1 period 1/4T");
    assert_eq!(runner.link_lfos[0].period, "1/4T");
    assert_eq!(tile(&runner, 2, 0), led_rgb(platform_core::palette::BLUE));
    let _ = press(&mut runner, 2, 0);
    assert_eq!(runner.link_lfos[0].period, "1/4");

    let _ = press(&mut runner, 7, 0);
    let _ = press(&mut runner, 7, 0);
    assert_eq!(runner.link_lfos[0].period, "8/1T");
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["linkLfos"][0]["period"],
        "8/1T"
    );
    assert_eq!(
        runner.menu.value_for_key("linkLfos.0.period").as_deref(),
        Some("8/1T")
    );
}

#[test]
fn a_period_change_keeps_the_wave_position() {
    let mut runner = lfo_runner();
    runner.transport.transport = RuntimeTransportState::Playing;
    internal_pulses(&mut runner, 24);
    assert_eq!(runner.link_lfos[0].phase_pulses, 24);

    let _ = press(&mut runner, 5, 0);
    assert_eq!(runner.link_lfos[0].period, "2/1");
    assert_eq!(runner.link_lfos[0].phase_pulses, 48, "a quarter of 192");

    let _ = press(&mut runner, 5, 0);
    assert_eq!(runner.link_lfos[0].period, "2/1T");
    assert_eq!(runner.link_lfos[0].phase_pulses, 32, "a quarter of 128");
}

#[test]
fn shift_tiles_set_depth_in_seven_steps() {
    let mut runner = lfo_runner();
    shift_press(&mut runner, 3, 0);
    assert_eq!(toast(&runner), "LFO1 depth 43%");
    assert_eq!(runner.link_lfos[0].depth_pct, 43);
    assert_eq!(
        runner.link_lfos[0].period, "1/1",
        "Shift never touches the period"
    );
    shift_press(&mut runner, 7, 2);
    assert_eq!(runner.link_lfos[2].depth_pct, 100);

    let _ = device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": true }),
    );
    assert_eq!(
        tile(&runner, 3, 0),
        led_rgb(platform_core::palette::MAGENTA)
    );
    assert_eq!(
        tile(&runner, 4, 0),
        led_rgb(dim_rgb(platform_core::palette::MAGENTA, 6))
    );
}

const LFO2_ENABLED: &str = "linkLfos.1.enabled";

/// Asserts that switching on target-less LFO2 left it off and its refusal toast standing.
fn assert_refused(runner: &NativeRunner) {
    assert_eq!(toast(runner), "LFO2: No binding");
    assert!(!runner.link_lfos[1].enabled);
    assert_eq!(
        runner.menu.value_for_key(LFO2_ENABLED).as_deref(),
        Some("false")
    );
}

/// An Aux turn that switches on an LFO with no target leaves its No binding toast standing,
/// not a stale "on" over it.
#[test]
fn an_aux_turn_on_a_target_less_lfo_keeps_its_no_binding_toast() {
    let mut runner = lfo_runner();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some(LFO2_ENABLED.into()),
        press_action: None,
    });
    runner.handle_aux_turn(0, 1).unwrap();
    assert_refused(&runner);
}

/// A fader param tile stepping a target-less LFO on answers as its Aux sibling does.
#[test]
fn a_fader_tile_on_a_target_less_lfo_keeps_its_no_binding_toast() {
    let mut runner = lfo_runner();
    assert!(runner
        .menu
        .set_number_value_for_key("play.faders.actionCols", 1));
    runner
        .apply_or_schedule_menu_key("play.faders.actionCols")
        .unwrap();
    assert!(runner
        .menu
        .set_enum_value_for_key("play.faders.tile.type", "param"));
    runner
        .apply_or_schedule_menu_key("play.faders.tile.type")
        .unwrap();
    press_key(
        &mut runner,
        &format!("play.faders.tile.target.{LFO2_ENABLED}"),
    );
    press_key(&mut runner, "play.faders.tile.map");
    let _ = press(&mut runner, 7, 3);
    assert_eq!(toast(&runner), "Assigned");
    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    let _ = press(&mut runner, 7, 3);
    assert_refused(&runner);
}

/// A slider pushed to the top of a target-less LFO's Enabled answers as its Aux sibling does.
#[test]
fn a_slider_on_a_target_less_lfo_keeps_its_no_binding_toast() {
    let mut runner = lfo_runner();
    press_key(&mut runner, &format!("play.faders.0.target.{LFO2_ENABLED}"));
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    let _ = press(&mut runner, 0, 7);
    assert_refused(&runner);
}
