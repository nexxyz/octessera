use super::tempo_modulation::{map_cc, send_cc};
use super::*;

fn edit_page_setting(runner: &mut NativeRunner, field: &str, delta: i32) {
    let key = runner.behavior_setting_key(0, field);
    assert!(runner.menu.focus_item_key(&key), "{key}");
    runner.menu.state.editing = true;
    turn_main(runner, delta);
    runner.menu.state.editing = false;
}

#[test]
fn shrinking_the_canvas_to_one_page_and_back_keeps_the_other_pages() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.rebuild_menu();
    edit_page_setting(&mut runner, "pagesX", 1);
    edit_page_setting(&mut runner, "pageX", 1);
    grid_tap(&mut runner, 0, 0);
    for (field, delta) in [("pageX", -1), ("pagesX", -1), ("pagesX", 1), ("pageX", 1)] {
        edit_page_setting(&mut runner, field, delta);
    }
    let state = runner.serialized_state_for_layer(0).unwrap();
    assert_eq!(state["pageX"], json!(2), "{state}");
    assert_eq!(state["tiles"][0], json!(true), "{state}");
}

#[test]
fn page_rows_follow_advance_and_a_settings_edit_keeps_the_page_in_view() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.rebuild_menu();
    edit_page_setting(&mut runner, "pagesX", 1);
    edit_page_setting(&mut runner, "advanceSteps", 1);
    runner.transport.transport = RuntimeTransportState::Playing;
    let advance = runner.layers[0].behavior_config["advanceSteps"]
        .as_u64()
        .unwrap() as u32;
    let step = runner.step_pulses_for_layer(0);
    internal_pulses(&mut runner, step * (advance + 1));
    let page_row =
        |runner: &NativeRunner| runner.menu.number_for_key("layers.0.build.sequencer.pageX");
    assert_eq!(
        runner.layers[0]
            .engine
            .state()
            .pages()
            .map(|pages| pages.playing),
        Some((2, 1))
    );
    assert_eq!(page_row(&runner), Some(2), "the row shows the page playing");
    edit_page_setting(&mut runner, "advanceSteps", 1);
    assert_eq!(
        runner.layers[0]
            .engine
            .state()
            .pages()
            .map(|pages| pages.playing),
        Some((2, 1)),
        "an Advance edit keeps the page in view"
    );
    assert_eq!(page_row(&runner), Some(2));
}

/// Launch Layer starts an advancing Sequencer over as Play does: the view goes back to page
/// 1, 1 and Advance counts from the bar again.
#[test]
fn a_launch_takes_an_advancing_sequencer_back_to_its_first_page() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.rebuild_menu();
    edit_page_setting(&mut runner, "pagesX", 1);
    edit_page_setting(&mut runner, "advanceSteps", 1);
    runner.transport.transport = RuntimeTransportState::Playing;
    let advance = runner.layers[0].behavior_config["advanceSteps"]
        .as_u64()
        .unwrap() as u32;
    let step = runner.step_pulses_for_layer(0);
    internal_pulses(&mut runner, step * (advance + 1));
    let page = |runner: &NativeRunner| {
        runner.layers[0]
            .engine
            .state()
            .pages()
            .map(|pages| pages.playing)
    };
    assert_eq!(page(&runner), Some((2, 1)));

    runner.play_live.launch[0].waiting.launch = true;
    while runner.play_live.launch[0].waiting.launch {
        internal_pulses(&mut runner, 1);
    }

    assert_eq!(page(&runner), Some((1, 1)));
    let row = "layers.0.build.sequencer.pageX";
    assert_eq!(runner.menu.number_for_key(row), Some(1));
}

/// Sync Layer leaves a quantized Keys layer's tap waiting for its step, as a sync before
/// the step would otherwise drop the note.
#[test]
fn a_sync_keeps_a_keys_tap_waiting_for_its_step() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        behavior_config: serde_json::json!({ "quantize": "step" }),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0]
        .engine
        .set_step_phase(platform_core::StepPhase::FirstHalf);
    runner.layers[0]
        .engine
        .on_input(platform_core::DeviceInput::GridPress { x: 0, y: 0 })
        .unwrap();

    runner.play_live.launch[0].waiting.sync = true;
    runner.transport.current_ppqn_pulse = 96;
    runner.transport.swung_ppqn_pulse = 96;
    runner.transport.unstepped_pulses = 1;
    let mut ticks = vec![Vec::new(); runner.layers.len()];
    runner.land_what_waits(96, None, &mut ticks).unwrap();

    assert!(!runner.play_live.launch[0].waiting.sync);
    let platform_core::NativeBehaviorState::Keys(keys) = runner.layers[0].engine.state() else {
        panic!("keys layer")
    };
    assert!(keys.pressed_tiles.iter().any(|pressed| *pressed));
}

/// A CC past the canvas shows the last page there is, as the menu does.
#[test]
fn a_cc_past_the_canvas_shows_the_page_in_view() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.rebuild_menu();
    runner.test_set_midi_enabled(true);
    edit_page_setting(&mut runner, "pagesX", 1);
    let row = "layers.0.build.sequencer.pageX";
    map_cc(&mut runner, 0, row);
    send_cc(&mut runner, 1, 127);
    internal_pulses(&mut runner, 2);
    assert_eq!(
        runner.layers[0]
            .engine
            .state()
            .pages()
            .map(|pages| pages.playing),
        Some((2, 1))
    );
    assert_eq!(runner.menu.number_for_key(row), Some(2));
}
