//! Sequencer tile levels played through the device: a tap, a held tile turned by Main, its
//! release, the toast, a layer switch while held, and the velocities the levels play at.

use super::intensity::velocities;
use super::*;

pub(super) fn sequencer() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.rebuild_menu();
    runner
}

pub(super) fn turn_row(runner: &mut NativeRunner, field: &str, delta: i8) {
    let key = runner.behavior_setting_key(0, field);
    assert!(runner.menu.focus_item_key(&key), "{key}");
    runner.menu.state.editing = true;
    turn_main(runner, i32::from(delta));
    runner.menu.state.editing = false;
}

pub(super) fn set_low_med_high(runner: &mut NativeRunner) {
    turn_row(runner, "levelMode", 1);
    let state = runner.serialized_state_for_layer(0).unwrap();
    assert_eq!(state["levelMode"], "low_med_high", "{state}");
}

pub(super) fn press(runner: &mut NativeRunner, (x, y): (usize, usize)) -> Vec<u8> {
    played(&device_input(
        runner,
        json!({ "type": "grid_press", "x": x, "y": y }),
    ))
}

pub(super) fn release(runner: &mut NativeRunner, (x, y): (usize, usize)) {
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
}

fn played(messages: &[RunnerMessage]) -> Vec<u8> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(velocities(events)),
            _ => None,
        })
        .flatten()
        .collect()
}

fn lit(runner: &NativeRunner, (x, y): (usize, usize)) -> bool {
    runner.layers[0].engine.model().unwrap().tiles[y * GRID_WIDTH + x]
}

fn toast(runner: &NativeRunner) -> String {
    runner.display.toast.as_ref().unwrap().message.clone()
}

#[test]
fn a_held_tile_turned_by_main_plays_its_new_level_and_stays_on() {
    let mut runner = sequencer();
    set_low_med_high(&mut runner);
    let tile = (3, 1);
    assert_eq!(press(&mut runner, tile), [96], "a tap lights at Med");
    release(&mut runner, tile);
    assert!(lit(&runner, tile));

    press(&mut runner, tile);
    turn_main(&mut runner, 1);
    assert_eq!(toast(&runner), "Tile 4,2: High");
    release(&mut runner, tile);
    assert!(lit(&runner, tile), "a turned tile stays on at its release");
    assert_eq!(press(&mut runner, tile), [127]);
    turn_main(&mut runner, -2);
    assert_eq!(toast(&runner), "Tile 4,2: Low");
    release(&mut runner, tile);

    runner.layers[0].link.intensity.amount_pct = 50;
    runner.refresh_all_layer_links();
    assert_eq!(
        press(&mut runner, tile),
        [32],
        "Link Intensity scales the level"
    );
    release(&mut runner, tile);
    assert!(
        !lit(&runner, tile),
        "a tap on a lit tile switches it off at the release"
    );
}

/// As an Aux, CC or fader bound to the row moves it.
#[test]
fn moving_a_level_row_moves_what_its_tiles_play() {
    let mut runner = sequencer();
    set_low_med_high(&mut runner);
    grid_tap(&mut runner, 0, 0);
    let world = runner.serialized_state_for_layer(0).unwrap();
    runner
        .apply_layer_behavior_config_deltas_from_modulation(0, &[("levelMed".into(), json!(50))])
        .unwrap();
    assert_eq!(
        runner.serialized_state_for_layer(0).unwrap()["tiles"],
        world["tiles"],
        "a bound row moves the level in place"
    );
    assert_eq!(press(&mut runner, (0, 0)), [50]);
}

#[test]
fn in_on_off_main_reaches_the_menu_and_the_tap_still_switches_the_tile_off() {
    let mut runner = sequencer();
    grid_tap(&mut runner, 2, 2);
    let cursor = runner.menu.state.cursor;
    press(&mut runner, (2, 2));
    turn_main(&mut runner, 1);
    assert_ne!(runner.menu.state.cursor, cursor, "Main keeps its meaning");
    assert!(runner
        .display
        .toast
        .as_ref()
        .is_none_or(|toast| !toast.message.starts_with("Tile")));
    release(&mut runner, (2, 2));
    assert!(!lit(&runner, (2, 2)));
}

#[test]
fn shift_held_over_a_held_tile_leaves_main_to_the_menu() {
    let mut runner = sequencer();
    set_low_med_high(&mut runner);
    grid_tap(&mut runner, 2, 2);
    press(&mut runner, (2, 2));
    device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": true }),
    );
    let cursor = runner.menu.state.cursor;
    turn_main(&mut runner, 1);
    device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": false }),
    );
    assert_ne!(runner.menu.state.cursor, cursor);
    release(&mut runner, (2, 2));
    assert!(!lit(&runner, (2, 2)), "the hold was never claimed");
}

#[test]
fn a_layer_switch_while_a_lit_tile_is_held_keeps_it_on() {
    let mut runner = sequencer();
    grid_tap(&mut runner, 5, 5);
    press(&mut runner, (5, 5));
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 3 }));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 3 }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_ne!(runner.active_layer_index, 0);
    release(&mut runner, (5, 5));
    assert!(lit(&runner, (5, 5)));
}

#[test]
fn main_keeps_its_meaning_over_a_held_tile_of_a_behavior_without_levels() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.rebuild_menu();
    let cursor = runner.menu.state.cursor;
    press(&mut runner, (2, 2));
    turn_main(&mut runner, 1);
    assert_ne!(runner.menu.state.cursor, cursor);
    release(&mut runner, (2, 2));
}

#[test]
fn the_scan_plays_each_tile_at_its_level() {
    let mut runner = sequencer();
    set_low_med_high(&mut runner);
    super::scan_events::scan_layer(&mut runner, 0);
    grid_tap(&mut runner, 1, 0);
    press(&mut runner, (1, 0));
    turn_main(&mut runner, 1);
    release(&mut runner, (1, 0));
    grid_tap(&mut runner, 4, 0);
    press(&mut runner, (4, 0));
    turn_main(&mut runner, -1);
    release(&mut runner, (4, 0));
    runner.transport.transport = RuntimeTransportState::Playing;
    let step = runner.step_pulses_for_layer(0);
    let mut events = Vec::new();
    for _ in 0..GRID_WIDTH * 2 {
        let messages = internal_pulses(&mut runner, step);
        events.extend(super::runner_messages::routed_events(&messages, false));
    }
    assert_eq!(velocities(&events), [127, 64, 127, 64]);
}

/// Whatever view is open over the menu, a held tile takes the Main turn.
#[test]
fn a_held_tile_takes_main_from_the_views_over_the_menu() {
    for full_screen in [false, true] {
        let mut runner = sequencer();
        set_low_med_high(&mut runner);
        let tile = (3, 1);
        grid_tap(&mut runner, tile.0, tile.1);
        let view = |runner: &mut NativeRunner| {
            if full_screen {
                assert!(runner.menu.focus_item_key("signal.global"));
                device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
                runner.display.full_screen_signal.is_some()
            } else {
                runner.menu.state.stack.clear();
                device_input(runner, json!({ "type": "button_a", "pressed": true }));
                device_input(runner, json!({ "type": "button_a", "pressed": false }));
                runner.display.performance_view
            }
        };
        assert!(view(&mut runner), "full screen {full_screen}");
        press(&mut runner, tile);
        turn_main(&mut runner, 1);
        assert_eq!(toast(&runner), "Tile 4,2: High");
        release(&mut runner, tile);
        assert!(lit(&runner, tile));
        assert_eq!(press(&mut runner, tile), [127]);
        release(&mut runner, tile);
    }
}
