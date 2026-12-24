//! The Sequencer's level rows through the device: which of them the menu shows in each Levels
//! mode, what Intensity plays, and what a mode change, a save and an older save keep.

use super::sequencer_levels::{press, release, sequencer, set_low_med_high, turn_row};
use super::*;
use crate::MidiControlChange;

const ROWS: [&str; 5] = [
    "levelMode",
    "intensity",
    "levelLow",
    "levelMed",
    "levelHigh",
];
const ON_OFF_ROWS: [&str; 2] = ["levelMode", "intensity"];
const LOW_MED_HIGH_ROWS: [&str; 4] = ["levelMode", "levelLow", "levelMed", "levelHigh"];

fn shown_rows(runner: &NativeRunner) -> Vec<&'static str> {
    ROWS.into_iter()
        .filter(|field| {
            let key = runner.behavior_setting_key(0, field);
            runner.menu.item_for_key(&key).is_some()
        })
        .collect()
}

fn row(runner: &NativeRunner, field: &str) -> Option<i32> {
    runner
        .menu
        .number_for_key(&runner.behavior_setting_key(0, field))
}

fn tap(runner: &mut NativeRunner, tile: (usize, usize)) -> Vec<u8> {
    let played = press(runner, tile);
    release(runner, tile);
    played
}

fn bind_aux1(runner: &mut NativeRunner, field: &str) {
    let key = runner.behavior_setting_key(0, field);
    assert!(runner.menu.focus_item_key(&key), "{key}");
    held(runner, "button_fn", |runner| {
        device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    });
    assert_eq!(aux1_key(runner), Some(key.as_str()));
}

fn aux1_key(runner: &NativeRunner) -> Option<&str> {
    runner.aux_bindings[0].as_ref()?.turn_key.as_deref()
}

fn turn_aux1(runner: &mut NativeRunner, delta: i32) {
    device_input(
        runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": delta }),
    );
}

fn reloaded(runner: &NativeRunner, change: impl FnOnce(&mut Value)) -> NativeRunner {
    let mut payload = runner.config_payload();
    change(&mut payload);
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_config_payload(payload).unwrap();
    loaded
}

#[test]
fn turning_levels_shows_the_rows_of_its_mode_at_once_and_keeps_editing_it() {
    let mut runner = sequencer();
    assert_eq!(shown_rows(&runner), ON_OFF_ROWS);
    let key = runner.behavior_setting_key(0, "levelMode");
    assert!(runner.menu.focus_item_key(&key));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    for (delta, rows) in [(1, &LOW_MED_HIGH_ROWS[..]), (-1, &ON_OFF_ROWS[..])] {
        turn_main(&mut runner, delta);
        assert_eq!(shown_rows(&runner), rows);
        assert_eq!(runner.menu.current_key(), Some(key.as_str()));
        assert!(runner.menu.state.editing);
    }
}

#[test]
fn an_inactive_layer_shows_the_rows_of_its_own_mode() {
    let mut runner = sequencer();
    set_low_med_high(&mut runner);
    runner.select_active_layer(1).unwrap();
    assert_eq!(shown_rows(&runner), LOW_MED_HIGH_ROWS);
    let key = runner.behavior_setting_key(0, "levelMode");
    assert!(runner.menu.focus_item_key(&key));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    turn_main(&mut runner, -1);
    assert_eq!(shown_rows(&runner), ON_OFF_ROWS);
}

#[test]
fn intensity_moves_what_every_lit_tile_plays_in_on_off() {
    let mut runner = sequencer();
    assert_eq!(row(&runner, "intensity"), Some(96));
    super::scan_events::scan_layer(&mut runner, 0);
    grid_tap(&mut runner, 1, 0);
    runner.transport.transport = RuntimeTransportState::Playing;
    let step = runner.step_pulses_for_layer(0);
    let pass = |runner: &mut NativeRunner| {
        let mut events = Vec::new();
        for _ in 0..GRID_WIDTH {
            let messages = internal_pulses(runner, step);
            events.extend(super::runner_messages::routed_events(&messages, false));
        }
        super::intensity::velocities(&events)
    };
    assert_eq!(pass(&mut runner), [96]);
    turn_row(&mut runner, "intensity", 1);
    let raised = row(&runner, "intensity").unwrap();
    assert!(raised > 96);
    assert_eq!(pass(&mut runner), [raised as u8]);
    bind_aux1(&mut runner, "intensity");
    turn_aux1(&mut runner, -2);
    let lowered = row(&runner, "intensity").unwrap();
    assert!(lowered < 96);
    assert_eq!(pass(&mut runner), [lowered as u8]);
}

#[test]
fn a_mode_round_trip_and_a_save_keep_values_levels_and_bindings() {
    let mut runner = sequencer();
    turn_row(&mut runner, "intensity", 1);
    let intensity = row(&runner, "intensity").unwrap();
    set_low_med_high(&mut runner);
    turn_row(&mut runner, "levelHigh", -1);
    let high = row(&runner, "levelHigh").unwrap();
    assert!(high < 127);
    grid_tap(&mut runner, 0, 0);
    press(&mut runner, (0, 0));
    turn_main(&mut runner, 1);
    release(&mut runner, (0, 0));
    bind_aux1(&mut runner, "levelHigh");
    let bound = runner.behavior_setting_key(0, "levelHigh");

    turn_row(&mut runner, "levelMode", -1);
    assert_eq!(row(&runner, "intensity"), Some(intensity));
    let mut runner = reloaded(&runner, |_| {});
    assert_eq!(shown_rows(&runner), ON_OFF_ROWS);
    assert_eq!(aux1_key(&runner), Some(bound.as_str()));
    assert_eq!(tap(&mut runner, (3, 3)), [intensity as u8]);
    turn_aux1(&mut runner, -1);
    assert_eq!(shown_rows(&runner), ON_OFF_ROWS);

    turn_row(&mut runner, "levelMode", 1);
    let moved = row(&runner, "levelHigh").unwrap();
    assert!(moved < high, "a bound hidden row takes the turn");
    let mut runner = reloaded(&runner, |_| {});
    assert_eq!(shown_rows(&runner), LOW_MED_HIGH_ROWS);
    assert_eq!(row(&runner, "levelHigh"), Some(moved));
    let high_tile = tap(&mut runner, (0, 0));
    assert_eq!(high_tile, [moved as u8], "still a High tile");
    assert_eq!(tap(&mut runner, (3, 3)), [96]);
    turn_row(&mut runner, "levelMode", -1);
    assert_eq!(row(&runner, "intensity"), Some(intensity));
}

#[test]
fn a_cc_on_levels_swaps_the_rows_and_one_on_a_hidden_row_still_sets_it() {
    let mut runner = sequencer();
    runner.test_set_midi_enabled(true);
    let intensity = runner.behavior_setting_key(0, "intensity");
    let mode = runner.behavior_setting_key(0, "levelMode");
    runner.midi_cc_mappings[0].target =
        Some(number_binding(&intensity, "Intensity", 0.0, 127.0, 1.0));
    runner.midi_cc_mappings[1].target = Some(NativeParamBinding {
        kind: "enum".into(),
        options: vec!["on_off".into(), "low_med_high".into()],
        ..number_binding(&mode, "Levels", 0.0, 1.0, 1.0)
    });
    let ccs = [0, 1].map(|slot| runner.midi_cc_mappings[slot].cc);
    let send = |runner: &mut NativeRunner, slot: usize, value: u8| {
        let change = MidiControlChange::parse(&[0xB0, ccs[slot], value]).unwrap();
        runner.send(change.into()).unwrap();
    };
    let name = "layers.0.name";
    assert!(runner.menu.focus_item_key(name));
    send(&mut runner, 1, 127);
    assert_eq!(shown_rows(&runner), LOW_MED_HIGH_ROWS);
    assert_eq!(runner.menu.current_key(), Some(name));
    send(&mut runner, 0, 20);
    assert_eq!(shown_rows(&runner), LOW_MED_HIGH_ROWS);
    send(&mut runner, 1, 0);
    assert_eq!(shown_rows(&runner), ON_OFF_ROWS);
    assert_eq!(row(&runner, "intensity"), Some(20));
    assert_eq!(tap(&mut runner, (2, 2)), [20]);
}

/// A release's save lists the settings it knew; a shipped patch leaves the block empty.
#[test]
fn a_save_from_before_the_level_rows_shows_and_plays_their_defaults() {
    let mut runner = sequencer();
    grid_tap(&mut runner, 1, 1);
    for emptied in [false, true] {
        let mut loaded = reloaded(&runner, |payload| {
            let build = &mut payload["runtimeConfig"]["layers"][0]["build"];
            assert!(ROWS
                .iter()
                .all(|field| build["savedState"].get(field).is_none()));
            let block = build["sequencer"].as_object_mut().unwrap();
            for field in ROWS {
                assert!(block.remove(field).is_some(), "{field}");
            }
            if emptied {
                block.clear();
            }
        });
        assert_eq!(shown_rows(&loaded), ON_OFF_ROWS);
        assert_eq!(row(&loaded, "intensity"), Some(96));
        assert_eq!(tap(&mut loaded, (5, 5)), [96]);
        set_low_med_high(&mut loaded);
        let levels = ["levelLow", "levelMed", "levelHigh"].map(|field| row(&loaded, field));
        assert_eq!(levels, [Some(64), Some(96), Some(127)]);
        assert_eq!(press(&mut loaded, (1, 1)), [96]);
    }
}
