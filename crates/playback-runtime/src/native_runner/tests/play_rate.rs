use super::*;

fn press(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    let mut messages = device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    messages.extend(device_input(
        runner,
        json!({ "type": "grid_release", "x": x, "y": y }),
    ));
    messages
}

fn shift(runner: &mut NativeRunner, pressed: bool) {
    let _ = device_input(
        runner,
        json!({ "type": "button_shift", "pressed": pressed }),
    );
}

fn shift_press(runner: &mut NativeRunner, x: usize, y: usize) {
    shift(runner, true);
    let _ = press(runner, x, y);
    shift(runner, false);
}

fn set_menu(runner: &mut NativeRunner, key: &str, value: &str) {
    runner.menu.set_enum_value_for_key(key, value);
    runner.apply_or_schedule_menu_key(key).unwrap();
}

fn rate_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[5].behavior_id = "none".into();
    for button in ["button_shift", "button_fn"] {
        let _ = device_input(&mut runner, json!({ "type": button, "pressed": true }));
    }
    let opened = press(&mut runner, GRID_WIDTH - 1, 3);
    for button in ["button_fn", "button_shift"] {
        let _ = device_input(&mut runner, json!({ "type": button, "pressed": false }));
    }
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Rate)
    );
    assert_eq!(snapshot_from(&opened)["display"]["toast"], "Rate");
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
fn rate_tiles_set_each_layers_saved_step_rate() {
    let mut runner = rate_runner();

    let _ = press(&mut runner, 6, 0);
    assert_eq!(toast(&runner), "L1 rate 1/4");
    assert_eq!(runner.layer_step_rate_pulses(runner.active_layer_index), 24);
    assert_eq!(
        runner.menu.value_for_key("algorithmStep").as_deref(),
        Some("1/4")
    );

    let _ = press(&mut runner, 1, 2);
    assert_eq!(toast(&runner), "L3 rate 1/16T");
    assert_eq!(runner.transport.layer_algorithm_step_pulses[2], 4);
    assert_eq!(runner.layer_step_rate_pulses(runner.active_layer_index), 24);

    let layers = runner.config_payload()["runtimeConfig"]["layers"].clone();
    assert_eq!(layers[0]["build"]["stepRate"], "1/4");
    assert_eq!(layers[2]["build"]["stepRate"], "1/16T");
}

#[test]
fn rate_leds_light_the_current_rate_and_skip_empty_layers() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 1, 2);

    assert_eq!(tile(&runner, 1, 2), led_rgb(platform_core::palette::BLUE));
    assert_eq!(
        tile(&runner, 2, 2),
        led_rgb(dim_rgb(platform_core::palette::GREEN, 5))
    );
    assert_eq!(
        tile(&runner, 3, 2),
        led_rgb(dim_rgb(platform_core::palette::BLUE, 5))
    );
    for x in 0..GRID_WIDTH {
        assert_eq!(tile(&runner, x, 5), led_rgb(platform_core::palette::BLACK));
    }

    runner.transport.layer_algorithm_step_pulses[3] = 96;
    for x in 0..GRID_WIDTH {
        assert_ne!(tile(&runner, x, 3), led_rgb(platform_core::palette::GREEN));
        assert_ne!(tile(&runner, x, 3), led_rgb(platform_core::palette::BLUE));
    }

    let before = runner.transport.layer_algorithm_step_pulses[5];
    let _ = press(&mut runner, 0, 5);
    assert_eq!(runner.transport.layer_algorithm_step_pulses[5], before);
}

#[test]
fn shift_view_shows_scan_units_and_dims_layers_that_are_not_scanning() {
    let mut runner = rate_runner();
    set_menu(&mut runner, "layers.2.link.scanMode", "scanning");
    let _ = press(&mut runner, 4, 2);

    shift(&mut runner, true);
    assert_eq!(tile(&runner, 2, 2), led_rgb(platform_core::palette::WHITE));
    assert_eq!(
        tile(&runner, 4, 2),
        led_rgb(dim_rgb(platform_core::palette::WHITE, 5))
    );
    assert_eq!(
        tile(&runner, 3, 2),
        led_rgb(dim_rgb(platform_core::palette::BLUE, 5))
    );
    for x in 0..GRID_WIDTH {
        assert_ne!(tile(&runner, x, 1), led_rgb(platform_core::palette::WHITE));
        assert_ne!(tile(&runner, x, 1), led_rgb(platform_core::palette::GREEN));
        assert_eq!(tile(&runner, x, 5), led_rgb(platform_core::palette::BLACK));
    }

    shift(&mut runner, false);
    assert_eq!(tile(&runner, 4, 2), led_rgb(platform_core::palette::GREEN));
    assert_eq!(
        tile(&runner, 2, 2),
        led_rgb(dim_rgb(platform_core::palette::GREEN, 5))
    );
}

#[test]
fn shift_press_sets_the_saved_scan_unit_and_leaves_step_rate() {
    let mut runner = rate_runner();
    set_menu(&mut runner, "layers.2.link.scanMode", "scanning");
    let step_rate = runner.transport.layer_algorithm_step_pulses[2];
    runner.pending.pending_autosave_payload_due_at = None;

    shift_press(&mut runner, 5, 2);
    assert_eq!(toast(&runner), "L3 scan 1/4T");
    assert_eq!(runner.layers[2].link.scan_unit, "1/4T");
    assert_eq!(runner.step_pulses_for_layer(2), 16);
    assert_eq!(
        runner
            .menu
            .value_for_key("layers.2.link.scanUnit")
            .as_deref(),
        Some("1/4T")
    );
    assert_eq!(runner.transport.layer_algorithm_step_pulses[2], step_rate);
    assert!(runner.pending.pending_autosave_payload_due_at.is_some());
    assert!(!runner.play_live.rate_resyncs[2]);
    let layers = runner.config_payload()["runtimeConfig"]["layers"].clone();
    assert_eq!(layers[2]["link"]["scanUnit"], "1/4T");
}

#[test]
fn shift_press_on_a_layer_that_is_not_scanning_changes_nothing() {
    let mut runner = rate_runner();
    let step_rate = runner.transport.layer_algorithm_step_pulses[2];

    shift_press(&mut runner, 5, 2);
    assert_eq!(toast(&runner), "L3: not scanning");
    assert_eq!(runner.layers[2].link.scan_mode, ScanMode::None);
    assert_eq!(runner.layers[2].link.scan_unit, "1/16");
    assert_eq!(runner.transport.layer_algorithm_step_pulses[2], step_rate);
    assert!(!runner.play_live.rate_resyncs[2]);
}

#[test]
fn shift_press_on_another_tile_no_longer_resyncs() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 6, 1);
    shift_press(&mut runner, 2, 1);
    assert!(!runner.play_live.rate_resyncs[1]);
    assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 24);
}

#[test]
fn pressing_the_lit_step_rate_tile_resyncs_the_layer_to_the_next_bar() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 6, 1);
    assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 24);
    runner.transport.transport = RuntimeTransportState::Playing;
    let _ = internal_pulses(&mut runner, 90);
    runner.transport.layer_pulse_accumulators[1] = 5;
    assert_ne!(runner.transport.layer_ticks[1], 0);

    let _ = press(&mut runner, 6, 1);
    assert_eq!(toast(&runner), "L2 resync");
    assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 24);
    let _ = internal_pulses(&mut runner, 5);
    assert_eq!(runner.transport.layer_pulse_accumulators[1], 10);

    assert!(!runner.layer_primed_at_play(1));
    let _ = internal_pulses(&mut runner, 1);
    assert_eq!(runner.transport.current_ppqn_pulse, 96);
    assert_eq!(runner.transport.layer_ticks[1], 0, "not primed, as at Play");
    assert_eq!(runner.transport.layer_pulse_accumulators[1], 0);
    let _ = internal_pulses(&mut runner, 24);
    assert_eq!(runner.transport.layer_ticks[1], 1);
    assert_eq!(runner.transport.layer_pulse_accumulators[1], 0);
}

#[test]
fn a_slower_rate_lands_its_next_step_on_the_beat() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 2, 1);
    assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 6);
    runner.transport.transport = RuntimeTransportState::Playing;
    for _ in 0..9 {
        let _ = internal_pulses(&mut runner, 1);
    }
    let ticks = runner.transport.layer_ticks[1];

    let _ = press(&mut runner, 6, 1);
    assert_eq!(toast(&runner), "L2 rate 1/4");
    let mut steps_at = Vec::new();
    for _ in 0..40 {
        let _ = internal_pulses(&mut runner, 1);
        if runner.transport.layer_ticks[1] != ticks + steps_at.len() as u64 {
            steps_at.push(runner.transport.current_ppqn_pulse);
        }
    }
    assert_eq!(steps_at, [24, 48]);
}

fn scanning_rows_runner() -> NativeRunner {
    let mut runner = rate_runner();
    let block = (0..GRID_WIDTH * GRID_HEIGHT)
        .map(|tile| tile % GRID_WIDTH < 2 && tile / GRID_WIDTH < 2)
        .collect::<Vec<_>>();
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Life, json!({ "cells": block }), None)
        .unwrap();
    let link = &mut runner.layers[0].link;
    link.scan_mode = ScanMode::Scanning;
    link.scan_axis = ScanAxis::Rows;
    link.scan_unit = "1/8T".into();
    link.activate.slot = 0;
    link.stable.slot = 0;
    scan_every_lit_step(link);
    link.y.pitch_steps = 1;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

#[test]
fn pressing_the_lit_tile_in_either_view_restarts_the_scan_on_the_next_bar() {
    for scan_view in [false, true] {
        let mut runner = scanning_rows_runner();
        let lit = if scan_view { 3 } else { 4 };
        let layer_one = |messages: &[RunnerMessage]| {
            musical_note_ons(messages)
                .into_iter()
                .filter(|(channel, _)| *channel == 0)
                .collect::<Vec<_>>()
        };
        let origin_notes = layer_one(&internal_pulses(&mut runner, 8));
        assert!(!origin_notes.is_empty());
        let _ = internal_pulses(&mut runner, 82);

        shift(&mut runner, scan_view);
        let _ = press(&mut runner, lit, 0);
        shift(&mut runner, false);
        assert_eq!(toast(&runner), "L1 resync", "scan view {scan_view}");
        assert_eq!(runner.layers[0].link.scan_unit, "1/8T");
        assert_eq!(runner.layer_step_rate_pulses(runner.active_layer_index), 12);

        let _ = internal_pulses(&mut runner, 5);
        let bar_notes = layer_one(&internal_pulses(&mut runner, 1));
        assert_eq!(runner.transport.current_ppqn_pulse, 96);
        assert!(bar_notes.is_empty(), "a scanning Life layer is not primed");
        assert_eq!(runner.transport.layer_ticks[0], 0);
        let _ = internal_pulses(&mut runner, 7);
        let first_notes = layer_one(&internal_pulses(&mut runner, 1));
        assert_eq!(first_notes, origin_notes, "scan view {scan_view}");
        assert_eq!(runner.transport.layer_ticks[0], 1);
        assert_eq!(runner.transport.layer_pulse_accumulators[0], 0);
    }
}

#[test]
fn stop_and_clear_all_drop_a_pending_resync() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 6, 1);
    let play = |runner: &mut NativeRunner| {
        for pressed in [true, false] {
            let _ = device_input(runner, json!({ "type": "button_s", "pressed": pressed }));
        }
    };
    play(&mut runner);
    let _ = internal_pulses(&mut runner, 50);
    let _ = press(&mut runner, 6, 1);
    assert!(runner.play_live.rate_resyncs[1]);

    shift(&mut runner, true);
    play(&mut runner);
    shift(&mut runner, false);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    play(&mut runner);
    let _ = internal_pulses(&mut runner, 100);
    assert!(
        runner.transport.layer_ticks[1] >= 4,
        "a stale resync restarted the layer at the bar: {}",
        runner.transport.layer_ticks[1]
    );

    let _ = press(&mut runner, 6, 1);
    runner.clear_patch_state().unwrap();
    assert!(!runner.play_live.rate_resyncs.contains(&true));
}

/// A Rate resync that takes a mono-lane Sequencer scan back to its first column while a lane's
/// note sounds ends that note at the bar, where the lane goes dark, instead of leaving it held
/// until the bar crosses the tile again a lap later.
#[test]
fn a_resync_jump_ends_the_note_of_a_lane_it_leaves_dark() {
    let mut runner = rate_runner();
    let tiles = (0..GRID_WIDTH * GRID_HEIGHT)
        .map(|tile| tile == GRID_WIDTH + 2)
        .collect::<Vec<_>>();
    let saved = json!({ "width": GRID_WIDTH, "height": GRID_HEIGHT, "tiles": tiles });
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Sequencer, Value::Null, Some(saved))
        .unwrap();
    let link = &mut runner.layers[0].link;
    link.scan_mode = ScanMode::Scanning;
    link.scan_axis = ScanAxis::Columns;
    link.scan_lanes = ScanLanes::Mono;
    link.scan_unit = "1/8T".into();
    link.activate.slot = 0;
    link.deactivate.slot = 0;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.transport.transport = RuntimeTransportState::Playing;

    for _ in 0..90 {
        let _ = internal_pulses(&mut runner, 1);
    }
    assert_eq!(runner.held_keys.held(0).len(), 1, "column 2 sounds");
    shift_press(&mut runner, 3, 0);
    assert_eq!(toast(&runner), "L1 resync");
    let _ = internal_pulses(&mut runner, 6);
    assert_eq!(runner.transport.current_ppqn_pulse, 96);
    assert!(!runner.play_live.rate_resyncs[0]);
    assert_eq!(
        runner.held_keys.held(0),
        Vec::<u8>::new(),
        "the bar's jump to column 0 ends lane 1's note"
    );
}

/// A Rate resync that takes a paging Sequencer back to page 1 turns the page as Advance does:
/// a lane lit on the page it leaves and on page 1's first column strikes again on the bar, as a
/// downbeat, instead of holding on.
#[test]
fn a_resync_back_to_page_one_strikes_its_first_lit_column() {
    let mut runner = rate_runner();
    let lane = |columns: std::ops::Range<usize>| {
        (0..GRID_WIDTH * GRID_HEIGHT)
            .map(|tile| tile / GRID_WIDTH == 1 && columns.contains(&(tile % GRID_WIDTH)))
            .collect::<Vec<_>>()
    };
    let saved = json!({
        "width": GRID_WIDTH,
        "height": GRID_HEIGHT,
        "tiles": lane(0..GRID_WIDTH),
        "pagesX": 2,
        "pageX": 2,
        "advanceSteps": 64,
        "pages": [
            { "x": 1, "y": 1, "tiles": lane(0..1) },
            { "x": 2, "y": 1, "tiles": lane(0..GRID_WIDTH) },
        ],
    });
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Sequencer, Value::Null, Some(saved))
        .unwrap();
    let link = &mut runner.layers[0].link;
    link.scan_mode = ScanMode::Scanning;
    link.scan_axis = ScanAxis::Columns;
    link.scan_lanes = ScanLanes::Mono;
    link.scan_unit = "1/8T".into();
    link.activate.slot = 0;
    link.deactivate.slot = 0;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.transport.transport = RuntimeTransportState::Playing;

    for _ in 0..90 {
        let _ = internal_pulses(&mut runner, 1);
    }
    assert_eq!(runner.held_keys.held(0).len(), 1, "page 2's lane sounds");
    shift_press(&mut runner, 3, 0);
    assert_eq!(toast(&runner), "L1 resync");
    let strikes = musical_note_ons(&internal_pulses(&mut runner, 6))
        .into_iter()
        .filter(|(channel, _)| *channel == 0)
        .count();
    assert_eq!(runner.transport.current_ppqn_pulse, 96);
    assert_eq!(strikes, 1, "page 1's first column is a downbeat");
    assert_eq!(runner.held_keys.held(0).len(), 1);
}

/// A layer that does not scan on a Hold instrument: Looper, Sequencer or pattern; `layer` 0.
fn direct_hold_runner(
    behavior: NativeBehavior,
    config: Value,
    saved: Option<Value>,
) -> NativeRunner {
    let mut runner = rate_runner();
    runner
        .replace_layer_engine_with_config(0, behavior, config, saved)
        .unwrap();
    let link = &mut runner.layers[0].link;
    link.scan_mode = ScanMode::None;
    link.activate.slot = 0;
    link.deactivate.slot = 0;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

/// Resyncs layer 1 on the bar at pulse 96 and returns the bar step's messages.
fn resync_layer_one_at_the_bar(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let _ = press(runner, 4, 0);
    assert_eq!(toast(runner), "L1 resync");
    let messages = internal_pulses(runner, 6);
    assert_eq!(runner.transport.current_ppqn_pulse, 96);
    assert!(!runner.play_live.rate_resyncs[0]);
    messages
}

/// A Rate resync that takes a direct Looper back to a loop start where a replayed tile is dark
/// ends that tile's Hold note on the bar, as the tile goes dark there, instead of leaving it
/// sounding until the loop lights the tile again.
#[test]
fn a_resync_ends_the_note_of_a_looper_tile_it_leaves_dark() {
    let tile = GRID_WIDTH + 2;
    let mut steps = vec![json!([]); 16];
    steps[2] = json!([{ "tile": tile, "kind": "press" }]);
    steps[14] = json!([{ "tile": tile, "kind": "release" }]);
    let saved = json!({ "mode": "play", "lengthSteps": 16, "steps": steps });
    let mut runner = direct_hold_runner(NativeBehavior::Looper, Value::Null, Some(saved));
    for _ in 0..90 {
        let _ = internal_pulses(&mut runner, 1);
    }
    assert_eq!(runner.held_keys.held(0).len(), 1, "the loop holds the tile");
    let _ = resync_layer_one_at_the_bar(&mut runner);
    assert_eq!(
        runner.held_keys.held(0),
        Vec::<u8>::new(),
        "the loop start leaves the tile dark"
    );
    let strikes = |messages: &[RunnerMessage]| {
        musical_note_ons(messages)
            .into_iter()
            .filter(|(channel, _)| *channel == 0)
            .count()
    };
    let restruck = (0..30)
        .map(|_| strikes(&internal_pulses(&mut runner, 1)))
        .sum::<usize>();
    assert_eq!(restruck, 1, "step 2 strikes it again");
    assert_eq!(runner.held_keys.held(0).len(), 1);
}

/// A Rate resync that takes a direct Advance Sequencer back to page 1 ends, at its first step after
/// the bar, the Hold note of a tile page 1 leaves dark and strikes page 1's own, as an Advance
/// page turn does.
#[test]
fn a_resync_back_to_page_one_ends_a_direct_sequencer_tile_it_leaves_dark() {
    let lane = |row: usize| {
        (0..GRID_WIDTH * GRID_HEIGHT)
            .map(|tile| tile == row * GRID_WIDTH + 2)
            .collect::<Vec<_>>()
    };
    let saved = json!({
        "width": GRID_WIDTH,
        "height": GRID_HEIGHT,
        "tiles": lane(1),
        "pagesX": 2,
        "pageX": 1,
        "advanceSteps": 6,
        "pages": [
            { "x": 1, "y": 1, "tiles": lane(1) },
            { "x": 2, "y": 1, "tiles": lane(3) },
        ],
    });
    let mut runner = direct_hold_runner(NativeBehavior::Sequencer, Value::Null, Some(saved));
    let mut held_on_page_two = Vec::new();
    for _ in 0..90 {
        let _ = internal_pulses(&mut runner, 1);
        if runner.layers[0].engine.state().page_in_view() == Some((2, 1)) {
            held_on_page_two = runner.held_keys.held(0);
        }
    }
    assert_eq!(
        runner.layers[0].engine.state().page_in_view(),
        Some((2, 1)),
        "page 2 in view before the bar"
    );
    assert_eq!(held_on_page_two.len(), 1, "page 2's tile sounds");
    let _ = resync_layer_one_at_the_bar(&mut runner);
    assert_eq!(
        runner.held_keys.held(0),
        held_on_page_two,
        "its first step comes after the bar"
    );
    for _ in 0..12 {
        let _ = internal_pulses(&mut runner, 1);
    }
    assert_eq!(runner.transport.layer_ticks[0], 1);
    let held = runner.held_keys.held(0);
    assert_eq!(held.len(), 1, "page 1's tile alone sounds: {held:?}");
    assert_ne!(held, held_on_page_two, "page 2's tile ended");
}
