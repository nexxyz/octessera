use super::*;

fn scanning_rows_runner() -> NativeRunner {
    let mut runner = rate_runner();
    let block = (0..GRID_WIDTH * GRID_HEIGHT)
        .map(|tile| tile % GRID_WIDTH < 2 && tile / GRID_WIDTH < 2)
        .collect::<Vec<_>>();
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Life, json!({ "cells": block }), None)
        .unwrap();
    runner.layers[0].behavior_config = json!({ "cells": block });
    let link = &mut runner.layers[0].link;
    link.scan_mode = ScanMode::Scanning;
    link.scan_axis = ScanAxis::Rows;
    link.scan_unit = "1/8T".into();
    link.activate.slot = 0;
    link.stable.slot = 0;
    scan_every_lit_step(link);
    link.y.pitch_steps = 1;
    runner.refresh_all_layer_links();
    let _ = midi_note_in::press_play(&mut runner);
    runner
}

/// Starts layer 1's steps and line over on its next step, so it is out of time with the song.
fn put_layer_one_off(runner: &mut NativeRunner) {
    let launch_at = std::mem::replace(&mut runner.launch_at, LaunchAt::Step);
    runner
        .press_launch(LaunchAction::RestartLayer, 0, false)
        .unwrap();
    while runner.change_is_queued() {
        let _ = internal_pulses(runner, 1);
    }
    runner.launch_at = launch_at;
}

fn is_in_time(runner: &NativeRunner, clock: LayerClock) -> bool {
    runner.clock_stands_in_time(0, clock)
}

fn pulses_to(runner: &mut NativeRunner, pulse: u64) {
    while runner.transport.current_ppqn_pulse < pulse {
        let _ = internal_pulses(runner, 1);
    }
}

fn layer_one_notes(messages: &[RunnerMessage]) -> Vec<(u8, u8)> {
    musical_note_ons(messages)
        .into_iter()
        .filter(|(channel, _)| *channel == 0)
        .collect()
}

/// In the Shift view the lit tile brings the scan back: from the bar on the layer plays what one that
/// never left the song's grid plays.
#[test]
fn pressing_the_lit_scan_unit_brings_the_scan_back_in_time() {
    let mut twin = scanning_rows_runner();
    pulses_to(&mut twin, 95);
    let mut runner = scanning_rows_runner();
    pulses_to(&mut runner, 40);
    put_layer_one_off(&mut runner);
    pulses_to(&mut runner, 90);
    assert!(!is_in_time(&runner, LayerClock::Line));

    shift_press(&mut runner, 3, 0);
    assert_eq!(toast(&runner), "L1 waits for bar");
    assert_eq!(runner.layers[0].link.scan_unit, "1/8T");

    pulses_to(&mut runner, 95);
    let mut heard = 0;
    for pulse in 96..300 {
        let notes = layer_one_notes(&internal_pulses(&mut runner, 1));
        assert_eq!(
            notes,
            layer_one_notes(&internal_pulses(&mut twin, 1)),
            "{pulse}"
        );
        heard += notes.len();
    }
    assert!(heard > 0);
    let [ours, theirs] = [&runner, &twin].map(|one| one.transport.layer_clocks[0].line);
    assert_eq!(ours, theirs);
}

#[test]
fn stop_and_clear_all_drop_a_waiting_sync() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 6, 1);
    let play = |runner: &mut NativeRunner| {
        for pressed in [true, false] {
            let _ = device_input(runner, json!({ "type": "button_s", "pressed": pressed }));
        }
    };
    let arm = |runner: &mut NativeRunner| {
        play(runner);
        let _ = internal_pulses(runner, 50);
        let _ = press(runner, 6, 1);
        assert!(runner.change_is_queued());
    };
    arm(&mut runner);
    shift(&mut runner, true);
    play(&mut runner);
    shift(&mut runner, false);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    assert!(!runner.change_is_queued());
    arm(&mut runner);
    runner.clear_patch_state().unwrap();
    assert!(!runner.change_is_queued());
}

/// A sync that moves a mono-lane Sequencer scan to another column while a lane's note sounds ends
/// that note at the bar, where the lane goes dark, instead of leaving it held until the bar
/// crosses the tile again a lap later.
#[test]
fn a_sync_jump_ends_the_note_of_a_lane_it_leaves_dark() {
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
    runner.refresh_all_layer_links();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.transport.transport = RuntimeTransportState::Playing;

    pulses_to(&mut runner, 66);
    put_layer_one_off(&mut runner);
    pulses_to(&mut runner, 90);
    assert_eq!(runner.held_keys.held(0).len(), 1, "column 2 sounds");
    shift_press(&mut runner, 3, 0);
    assert_eq!(toast(&runner), "L1 waits for bar");
    let _ = internal_pulses(&mut runner, 6);
    assert_eq!(runner.transport.current_ppqn_pulse, 96);
    assert!(is_in_time(&runner, LayerClock::Line));
    assert_eq!(
        runner.held_keys.held(0),
        Vec::<u8>::new(),
        "the bar's jump to column 4 ends lane 1's note"
    );
}

/// A restart that takes a paging Sequencer back to page 1 turns the page as Advance does. Restart
/// Behavior leaves the scan line where it is, at column 4, and a run lit on both pages rings on.
/// Restart Layer starts like Play: the note ends and the first column strikes.
#[test]
fn a_restart_back_to_page_one_strikes_only_where_the_whole_layer_starts_over() {
    for (action, first_lit, expected) in [
        (LaunchAction::RestartBehavior, 4, 0),
        (LaunchAction::RestartLayer, 0, 1),
    ] {
        restart_back_to_page_one(action, first_lit, expected);
    }
}

fn restart_back_to_page_one(action: LaunchAction, first_lit: usize, expected: usize) {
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
            { "x": 1, "y": 1, "tiles": lane(first_lit..first_lit + 1) },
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
    runner.refresh_all_layer_links();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    let _ = midi_note_in::press_play(&mut runner);
    runner.layers[0].engine.turn_page((2, 1));

    for _ in 0..90 {
        let _ = internal_pulses(&mut runner, 1);
    }
    assert_eq!(runner.held_keys.held(0).len(), 1, "page 2's lane sounds");
    runner.press_launch(action, 0, false).unwrap();
    let strikes = musical_note_ons(&internal_pulses(&mut runner, 6))
        .into_iter()
        .filter(|(channel, _)| *channel == 0)
        .count();
    assert_eq!(runner.transport.current_ppqn_pulse, 96);
    assert_eq!(strikes, expected, "{action:?}");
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
    runner.refresh_all_layer_links();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

/// Syncs layer 1 on the bar at pulse 96 and returns the bar step's messages.
fn sync_layer_one_at_the_bar(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let _ = press(runner, 4, 0);
    assert_eq!(toast(runner), "L1 waits for bar");
    let messages = internal_pulses(runner, 6);
    assert_eq!(runner.transport.current_ppqn_pulse, 96);
    assert!(is_in_time(runner, LayerClock::Behavior));
    messages
}

fn looper_with(steps: Vec<Value>) -> NativeRunner {
    let saved = json!({ "mode": "play", "lengthSteps": 16, "steps": steps });
    direct_hold_runner(NativeBehavior::Looper, Value::Null, Some(saved))
}

/// Puts the Looper of layer 1 at step `step` of its loop for its next step, off the song.
fn stand_layer_one_off(runner: &mut NativeRunner, step: usize) {
    runner.layers[0].engine.start_world_at(step);
    assert!(!is_in_time(runner, LayerClock::Behavior));
}

/// A sync that moves a direct Looper to a step where a replayed tile is dark ends that tile's Hold
/// note on the bar, as the tile goes dark there, instead of leaving it sounding until the loop
/// lights the tile again.
#[test]
fn a_sync_ends_the_note_of_a_looper_tile_it_leaves_dark() {
    let tile = GRID_WIDTH + 2;
    let mut steps = vec![json!([]); 16];
    steps[2] = json!([{ "tile": tile, "kind": "press" }]);
    steps[6] = json!([{ "tile": tile, "kind": "release" }]);
    let mut runner = looper_with(steps);
    pulses_to(&mut runner, 80);
    stand_layer_one_off(&mut runner, 2);
    pulses_to(&mut runner, 90);
    assert_eq!(runner.held_keys.held(0).len(), 1, "the loop holds the tile");
    let _ = sync_layer_one_at_the_bar(&mut runner);
    assert_eq!(
        runner.held_keys.held(0),
        Vec::<u8>::new(),
        "step 8 leaves the tile dark"
    );
    let struck = (97..=216)
        .filter(|_| !layer_one_notes(&internal_pulses(&mut runner, 1)).is_empty())
        .count();
    assert_eq!(struck, 1, "step 2 strikes it again");
    assert_eq!(runner.held_keys.held(0).len(), 1);
}

/// A restart takes a direct Advance Sequencer back to page 1: on the bar page 2's Hold note ends,
/// and page 1 is there as at Play, so it strikes where the pages turn. A sync leaves the page in
/// view.
#[test]
fn a_restart_goes_back_to_page_one_and_a_sync_keeps_the_page() {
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
    for restarts in [true, false] {
        let mut runner =
            direct_hold_runner(NativeBehavior::Sequencer, Value::Null, Some(saved.clone()));
        runner.layers[0].behavior_config = json!({ "pagesX": 2, "advanceSteps": 6 });
        let page = |runner: &NativeRunner| playing_page(runner, 0);
        let mut held_on_page_two = Vec::new();
        for _ in 0..90 {
            let _ = internal_pulses(&mut runner, 1);
            if page(&runner) == (2, 1) {
                held_on_page_two = runner.held_keys.held(0);
            }
        }
        assert_eq!(page(&runner), (2, 1), "page 2 in view before the bar");
        assert_eq!(held_on_page_two.len(), 1, "page 2's tile sounds");
        if restarts {
            runner
                .press_launch(LaunchAction::RestartLayer, 0, false)
                .unwrap();
            let _ = internal_pulses(&mut runner, 6);
            assert_eq!(runner.transport.layer_clocks[0].behavior.ticks, 1);
            assert_eq!(page(&runner), (1, 1));
            assert_eq!(runner.held_keys.held(0), Vec::<u8>::new());
            let _ = internal_pulses(&mut runner, 6 * 12);
            assert_eq!(page(&runner), (2, 1), "six steps after the restart");
            assert_eq!(runner.held_keys.held(0), held_on_page_two);
        } else {
            runner.start_clock_over(0, LayerClock::Behavior);
            stand_layer_one_off(&mut runner, 1);
            let _ = sync_layer_one_at_the_bar(&mut runner);
            assert_eq!(page(&runner), (2, 1));
            assert_eq!(runner.held_keys.held(0), held_on_page_two);
        }
    }
}

/// A sync of a direct Looper whose loop strikes the same tile on every step, as a hat on every
/// sixteenth, still strikes it on the bar's step, though the tile was lit from the step before:
/// the recorded press strikes it again there as on any other step.
#[test]
fn a_sync_keeps_a_looper_strike_on_a_tile_lit_from_the_step_before() {
    let tile = GRID_WIDTH + 2;
    let mut runner = looper_with(vec![json!([{ "tile": tile, "kind": "press" }]); 16]);
    pulses_to(&mut runner, 80);
    stand_layer_one_off(&mut runner, 2);
    pulses_to(&mut runner, 90);
    assert_eq!(runner.held_keys.held(0).len(), 1, "the loop holds the tile");
    let mut struck = layer_one_notes(&sync_layer_one_at_the_bar(&mut runner)).len();
    assert_eq!(struck, 1, "the bar's step strikes the tile");
    for _ in 0..12 {
        struck += layer_one_notes(&internal_pulses(&mut runner, 1)).len();
    }
    assert_eq!(struck, 2, "every step strikes the tile, the bar's too");
    assert_eq!(runner.held_keys.held(0).len(), 1);
}
