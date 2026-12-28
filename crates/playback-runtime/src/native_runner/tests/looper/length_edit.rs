//! Turning a Looper's Length or clearing its loop leaves the loop playing in time.

use super::taps::hold_looper;
use super::*;

fn edit_length(runner: &mut NativeRunner, delta: i32) -> Vec<RunnerMessage> {
    runner.menu.open_labels(&["Build", "L1: looper"]);
    runner.menu.select_label("Length");
    runner.menu.state.editing = true;
    device_input(runner, json!({ "type": "button_fn", "pressed": true }));
    let messages = device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": delta, "id": "main" }),
    );
    device_input(runner, json!({ "type": "button_fn", "pressed": false }));
    messages
}

/// A loop whose length only its saved world holds, as in a shipped patch, shows it on its Length
/// row.
#[test]
fn a_length_only_the_world_holds_shows_on_the_length_row() {
    let mut runner = hold_looper(12);
    runner.set_layer_behavior_config(0, Value::Null);
    let key = "layers.0.build.looper.lengthSteps";
    let item = runner.behavior_target_item_for_layer(0, key).unwrap();
    assert!(
        matches!(
            item.value,
            crate::native_menu::NativeMenuValue::Number { value: 12, .. }
        ),
        "{:?}",
        item.value
    );
}

/// A Length turn while a loop note sounds keeps the note and the loop's place.
#[test]
fn a_length_turn_keeps_the_sounding_loop_note() {
    let mut runner = hold_looper(4);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    pulse_step(&mut runner);
    pulse_step(&mut runner);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    pulse_step(&mut runner);
    pulse_step(&mut runner);
    assert_eq!(looper_mode_and_step(&runner).1, 1);
    runner.layer_behavior_rebuilds = 0;

    let mut released = Vec::new();
    for delta in [1, 1, -1] {
        released.extend(words(&edit_length(&mut runner, delta), false));
    }

    assert!(released.is_empty(), "{released:?}");
    assert_eq!(runner.layer_behavior_rebuilds, 0);
    assert_eq!(runner.active_layer().behavior_config["lengthSteps"], 5);
    assert_eq!(looper_mode_and_step(&runner).1, 1);
    let tile = platform_core::grid_index(2, 3);
    assert!(runner.active_engine().model().unwrap().tiles[tile]);
    let off = words(&internal_pulses(&mut runner, 24), false);
    assert_eq!(off.len(), 1, "the recorded release still ends it: {off:?}");
}

/// Shrinking Length below the loop's place wraps that into the new window and keeps the steps past it.
#[test]
fn a_length_shrink_below_the_loops_place_wraps_it() {
    let mut runner = hold_looper(4);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    pulse_step(&mut runner);
    pulse_step(&mut runner);
    pulse_step(&mut runner);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    assert_eq!(looper_mode_and_step(&runner).1, 0);
    pulse_step(&mut runner);
    pulse_step(&mut runner);
    assert_eq!(looper_mode_and_step(&runner).1, 2);
    edit_length(&mut runner, -1);
    edit_length(&mut runner, -1);
    assert_eq!(runner.active_layer().behavior_config["lengthSteps"], 2);
    assert_eq!(looper_mode_and_step(&runner).1, 0);
    let state = runner.active_engine().serialized_state().unwrap();
    assert_eq!(state["steps"].as_array().unwrap().len(), 4);
    assert_eq!(state["steps"][3].as_array().unwrap().len(), 1);
}

/// A key held from step 3 of a 4-step loop through a shrink to 3 steps: its press lies outside
/// the new window, so its release records nothing and the tile's in-window note, pressed at
/// step 0 and released at step 2, keeps its length.
#[test]
fn a_release_whose_press_a_length_shrink_left_outside_records_nothing() {
    let mut runner = hold_looper(4);
    let press = json!({ "type": "grid_press", "x": 2, "y": 3 });
    let release = json!({ "type": "grid_release", "x": 2, "y": 3 });
    device_input(&mut runner, press.clone());
    pulse_step(&mut runner);
    pulse_step(&mut runner);
    device_input(&mut runner, release.clone());
    pulse_step(&mut runner);
    device_input(&mut runner, press);
    edit_length(&mut runner, -1);
    assert_eq!(runner.active_layer().behavior_config["lengthSteps"], 3);
    pulse_step(&mut runner);
    pulse_step(&mut runner);
    device_input(&mut runner, release);

    let tile = platform_core::grid_index(2, 3);
    let state = runner.active_engine().serialized_state().unwrap();
    assert_eq!(
        state["steps"],
        json!([
            [{ "tile": tile, "kind": "press" }],
            [],
            [{ "tile": tile, "kind": "release" }],
            [{ "tile": tile, "kind": "press" }],
        ])
    );
}

/// Clear Loop keeps the loop's place, so what is recorded next lands on the bar.
#[test]
fn clear_loop_keeps_the_loops_place() {
    let mut runner = hold_looper(4);
    pulse_step(&mut runner);
    assert_eq!(looper_mode_and_step(&runner).1, 2);
    runner.menu.open_labels(&["Build", "L1: looper"]);
    runner.menu.select_label("Clear Loop");
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(looper_mode_and_step(&runner).1, 2);
}
