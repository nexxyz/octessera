//! A layer switch or a Play page lets a held Looper pad up at once, and a finger-up reaches only
//! the layers that took the press.

use super::super::super::play_pages::{play_page_at, PlayBank};
use super::taps::{hold_looper, ons};
use super::*;

fn fn_grid_tap(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    [
        json!({ "type": "button_fn", "pressed": true }),
        json!({ "type": "grid_press", "x": x, "y": y }),
        json!({ "type": "grid_release", "x": x, "y": y }),
        json!({ "type": "button_fn", "pressed": false }),
    ]
    .into_iter()
    .flat_map(|input| device_input(runner, input))
    .collect()
}

fn recorded(runner: &NativeRunner, layer: usize) -> Value {
    runner.layers[layer].engine.serialized_state().unwrap()["steps"].clone()
}

fn nothing_recorded(runner: &NativeRunner, layer: usize) -> bool {
    recorded(runner, layer)
        .as_array()
        .unwrap()
        .iter()
        .all(|step| step.as_array().is_some_and(Vec::is_empty))
}

/// Hold a Looper pad, pick another layer or open a Play page: the sound ends, the pad goes dark
/// and the overdub records the release at the switch; the finger-up after it plays and records
/// nothing.
#[test]
fn a_switch_lets_a_held_looper_pad_up_at_once() {
    let tile = platform_core::grid_index(2, 3);
    for play_page in [false, true] {
        let mut runner = hold_looper(4);
        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        let on = words(&press, false);
        assert_eq!(on.len(), 1, "play page {play_page}: {on:?}");
        pulse_step(&mut runner);
        let switch = if play_page {
            let row = (0..GRID_HEIGHT)
                .find(|row| play_page_at(PlayBank::Technical, *row).is_some())
                .unwrap();
            let switch = fn_grid_tap(&mut runner, GRID_WIDTH - 1, row);
            assert_ne!(runner.active_play_mode, ActivePlayMode::None);
            switch
        } else {
            let switch = fn_grid_tap(&mut runner, 0, display_layer_index_from_y(1));
            assert_eq!(runner.active_layer_index, 1);
            switch
        };
        assert_eq!(
            words(&switch, false),
            [on[0].replace('+', "-")],
            "play page {play_page}"
        );
        let engine = &runner.layers[0].engine;
        assert!(
            !engine.model().unwrap().tiles[tile],
            "play page {play_page}"
        );
        let steps = recorded(&runner, 0);
        assert_eq!(
            steps[1],
            json!([{ "tile": tile, "kind": "release" }]),
            "play page {play_page}"
        );
        pulse_step(&mut runner);
        // The switch's autosave sends a snapshot of its own once due, so it goes out first.
        runner.make_deferred_work_due_now();
        runner.flush_deferred_menu_apply().unwrap();
        assert!(!runner.deferred_work_pending());

        let release = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 3 }),
        );

        assert!(words(&release, false).is_empty(), "play page {play_page}");
        assert_eq!(snapshots(&release), 1, "play page {play_page}");
        assert_eq!(recorded(&runner, 0), steps, "play page {play_page}");
    }
}

/// Hold a tile on a Keys layer, switch to a Looper in Overdub, let go: the switch ends the Keys
/// note, and the Looper, which never took the press, records no lone release to cut that tile's
/// note on every pass.
#[test]
fn a_finger_up_after_a_switch_to_a_looper_records_nothing() {
    let mut runner = hold_looper(4);
    runner
        .replace_layer_engine_with_config(1, NativeBehavior::Keys, Value::Null, None)
        .unwrap();
    runner.layers[1].link.activate.slot = 0;
    runner.refresh_all_layer_links();
    fn_grid_tap(&mut runner, 0, display_layer_index_from_y(1));
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    let on = words(&press, false);
    assert_eq!(on.len(), 1, "{on:?}");

    let switch = fn_grid_tap(&mut runner, 0, display_layer_index_from_y(0));
    assert_eq!(runner.active_layer_index, 0);
    assert_eq!(words(&switch, false), [on[0].replace('+', "-")]);
    assert!(!runner.layers[1].engine.model().unwrap().tiles[platform_core::grid_index(2, 3)]);
    pulse_step(&mut runner);

    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );

    assert!(words(&release, false).is_empty());
    assert!(nothing_recorded(&runner, 0), "{}", recorded(&runner, 0));
    let pass = words(&internal_pulses(&mut runner, 12 * 8), false);
    assert!(pass.is_empty(), "{pass:?}");
}

fn snapshots(messages: &[RunnerMessage]) -> usize {
    messages
        .iter()
        .filter(|message| matches!(message, RunnerMessage::Snapshot { .. }))
        .count()
}

/// A switch lets up a Looper pad that took the press even when no live key was kept for it:
/// with Tile On on no instrument, or after a Root turn's drain let the key go mid-hold.
#[test]
fn a_switch_lets_the_looper_pad_up_without_a_live_key() {
    let tile = platform_core::grid_index(2, 3);
    for drained in [false, true] {
        let mut runner = hold_looper(4);
        if !drained {
            runner.layers[0].link.activate.slot = INSTRUMENT_COUNT;
            runner.refresh_all_layer_links();
        }
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        if drained {
            runner.edit_menu_key("layers.0.link.pitch.root", 2).unwrap();
        }
        pulse_step(&mut runner);
        fn_grid_tap(&mut runner, 0, display_layer_index_from_y(1));
        assert_eq!(runner.active_layer_index, 1);

        let engine = &runner.layers[0].engine;
        assert!(!engine.model().unwrap().tiles[tile], "drained {drained}");
        assert_eq!(
            recorded(&runner, 0)[1],
            json!([{ "tile": tile, "kind": "release" }]),
            "drained {drained}"
        );
    }
}

/// A finger held on a replayed tile, let go after the loop's release of that tile passed: the tile
/// goes dark and its loop note ends by the next step.
#[test]
fn a_pad_let_go_after_the_loops_release_ends_the_loop_note() {
    let mut runner = hold_looper(4);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    pulse_step(&mut runner);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    runner
        .trigger_layer_behavior_action_result(0, "setMode:play".into())
        .unwrap();
    internal_pulses(&mut runner, 12 * 2);
    assert!(runner.held_keys.held(0).is_empty());

    internal_pulses(&mut runner, 12);
    let held = runner.held_keys.held(0);
    assert_eq!(held.len(), 1, "the loop strikes its tile");
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    pulse_step(&mut runner);
    assert_eq!(runner.held_keys.held(0), held, "the pad keeps the tile lit");
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    pulse_step(&mut runner);

    assert!(
        runner.held_keys.held(0).is_empty(),
        "{:?}",
        runner.held_keys.held(0)
    );
}

/// A pad or a Notes In key held across Restart Layer, by Shift + Back or the menu row, sounds on
/// until it goes up, while its recording ends there: letting go afterwards adds nothing to it.
#[test]
fn a_key_held_across_a_restart_keeps_its_recorded_end() {
    let restarts: [fn(&mut NativeRunner); 2] = [
        super::super::restart_layer::shift_back,
        super::super::restart_layer::restart_row,
    ];
    for restart in restarts {
        for keyboard in [false, true] {
            let mut runner = super::super::midi_note_in::playing_looper();
            let tile = platform_core::grid_index(2, 0);
            let note = super::super::midi_note_in::tile_notes()[tile];
            let key = |runner: &mut NativeRunner, down: bool| {
                if keyboard {
                    let status = if down { 0x90 } else { 0x80 };
                    super::super::midi_note_in::send_note(runner, [status, note, 100])
                } else {
                    let input = if down { "grid_press" } else { "grid_release" };
                    device_input(runner, json!({ "type": input, "x": 2, "y": 0 }))
                }
            };
            let press = key(&mut runner, true);
            assert_eq!(ons(&words(&press, false)), 1, "keyboard {keyboard}");
            internal_pulses(&mut runner, 12 * 3);

            restart(&mut runner);

            let steps = recorded(&runner, 0);
            let kinds = |steps: &Value| {
                steps
                    .as_array()
                    .unwrap()
                    .iter()
                    .flat_map(|step| step.as_array().unwrap())
                    .map(|event| event["kind"].as_str().unwrap().to_owned())
                    .collect::<Vec<_>>()
            };
            assert_eq!(kinds(&steps), ["press", "release"], "keyboard {keyboard}");
            assert_eq!(runner.held_keys.held(0).len(), 1, "keyboard {keyboard}");

            key(&mut runner, false);

            assert!(runner.held_keys.held(0).is_empty(), "keyboard {keyboard}");
            assert_eq!(recorded(&runner, 0), steps, "keyboard {keyboard}");
        }
    }
}
