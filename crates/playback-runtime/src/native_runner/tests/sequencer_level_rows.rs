//! The Sequencer's level rows through the device: which of them the menu shows in each Levels
//! mode, what Intensity plays, and what a mode change, a save and an older save keep.

use super::sequencer_levels::{press, release, sequencer, set_low_med_high, turn_row};
use super::*;
use crate::native_runner::led_color::LedColor;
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

/// The level rows Main reaches on the Build page of layer 1, in page order; every page it draws
/// on the way must show no other.
fn shown_rows(runner: &NativeRunner) -> Vec<&'static str> {
    let mut menu = runner.menu.clone();
    assert!(menu.focus_item_key(&runner.behavior_setting_key(0, "levelMode")));
    let field_of = |key: Option<&str>| {
        ROWS.into_iter()
            .find(|field| key == Some(runner.behavior_setting_key(0, field).as_str()))
    };
    let mut shown = Vec::new();
    let mut drawn = std::collections::BTreeSet::new();
    while let Some(field) = field_of(menu.current_key()) {
        shown.push(field);
        let keys = menu.snapshot().line_keys;
        drawn.extend(keys.iter().filter_map(|key| field_of(key.as_deref())));
        menu.turn(1);
    }
    assert_eq!(drawn, shown.iter().copied().collect());
    shown
}

fn levels_binding(runner: &NativeRunner) -> NativeParamBinding {
    let key = runner.behavior_setting_key(0, "levelMode");
    NativeParamBinding {
        kind: "enum".into(),
        options: vec!["on_off".into(), "low_med_high".into()],
        ..number_binding(&key, "Levels", 0, 1, 1)
    }
}

fn intensity_binding(runner: &NativeRunner) -> NativeParamBinding {
    let key = runner.behavior_setting_key(0, "intensity");
    number_binding(&key, "Intensity", 0, 127, 1)
}

/// What changes when the menu tree is searched or layer 1's Build rows are built anew.
fn menu_work(runner: &NativeRunner) -> (usize, usize, *const crate::native_menu::NativeMenuItem) {
    let menu = &runner.menu;
    let rows = &menu.root.children[0].children[0].children;
    let searches = menu.root.tree_searches();
    (searches, menu.rebuild_count, rows.as_ptr())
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

fn press_main(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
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
    press_main(&mut runner);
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
    press_main(&mut runner);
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
    grid_tap(&mut runner, 0, 0);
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
    assert_eq!(tap(&mut runner, (0, 0)), [64], "High steps to Low");
    assert_eq!(tap(&mut runner, (3, 3)), [moved as u8], "Med to High");
    turn_row(&mut runner, "levelMode", -1);
    assert_eq!(row(&runner, "intensity"), Some(intensity));
}

#[test]
fn a_cc_on_levels_swaps_the_rows_and_one_on_a_hidden_row_still_sets_it() {
    let mut runner = sequencer();
    runner.test_set_midi_enabled(true);
    runner.midi_cc_mappings[0].target = Some(intensity_binding(&runner));
    runner.midi_cc_mappings[1].target = Some(levels_binding(&runner));
    let ccs = [0, 1].map(|slot| runner.midi_cc_mappings[slot].cc);
    let send = |runner: &mut NativeRunner, slot: usize, value: u8| {
        let change = MidiControlChange::parse(&[0xB0, ccs[slot], value]).unwrap();
        runner.send(change.into()).unwrap();
        runner.catch_up_menu();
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

    let key = runner.behavior_setting_key(0, "intensity");
    assert!(runner.menu.focus_item_key(&key));
    press_main(&mut runner);
    assert!(runner.menu.state.editing);
    send(&mut runner, 1, 127);
    runner.capture_display_scene().unwrap();
    assert_eq!(runner.menu.current_key(), Some(key.as_str()));
    turn_main(&mut runner, 1);
    assert_ne!(row(&runner, "intensity"), Some(20), "its edit goes on");
    press_main(&mut runner);
    let low = runner.behavior_setting_key(0, "levelLow");
    assert_eq!(runner.menu.current_key(), Some(low.as_str()));
    assert!(!runner.menu.state.editing);
    turn_main(&mut runner, 1);
    assert_eq!(row(&runner, "levelLow"), Some(64));
    let med = runner.behavior_setting_key(0, "levelMed");
    assert_eq!(runner.menu.current_key(), Some(med.as_str()));
}

/// No frame is drawn between the CC and the input, so only the input can move the cursor; a held
/// button goes down before the CC, as its own press draws one, and the display clock stands still,
/// as the next step of an animation draws one too.
#[test]
fn an_input_right_after_a_cc_hid_the_cursors_row_acts_on_the_next_row_shown() {
    let on_intensity = || {
        let mut runner = sequencer();
        runner
            .display
            .transients
            .set_test_now(std::time::Instant::now());
        runner.test_set_midi_enabled(true);
        runner.midi_cc_mappings[0].target = Some(levels_binding(&runner));
        let key = runner.behavior_setting_key(0, "intensity");
        assert!(runner.menu.focus_item_key(&key));
        runner
    };
    let hide = |runner: &mut NativeRunner| {
        let cc = runner.midi_cc_mappings[0].cc;
        let change = MidiControlChange::parse(&[0xB0, cc, 127]).unwrap();
        runner.send(change.into()).unwrap();
        assert!(runner.menu.root.closed.get(), "the menu is behind the CC");
    };
    let [low, med] =
        ["levelLow", "levelMed"].map(|field| sequencer().behavior_setting_key(0, field));

    let mut turned = on_intensity();
    hide(&mut turned);
    turn_main(&mut turned, 1);
    assert_eq!(turned.menu.current_key(), Some(med.as_str()));
    assert_eq!(row(&turned, "intensity"), Some(96));

    let mut pressed = on_intensity();
    hide(&mut pressed);
    press_main(&mut pressed);
    assert!(pressed.menu.state.editing);
    turn_main(&mut pressed, 1);
    assert_eq!(pressed.menu.current_key(), Some(low.as_str()));
    assert!(row(&pressed, "levelLow") > Some(64));
    assert_eq!(row(&pressed, "intensity"), Some(96));

    let mut bound = on_intensity();
    held(&mut bound, "button_fn", |runner| {
        hide(runner);
        device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    });
    assert_eq!(aux1_key(&bound), Some(low.as_str()));

    let mut mapped = on_intensity();
    held(&mut mapped, "button_shift", |runner| {
        hide(runner);
        grid_tap(runner, 3, 0);
    });
    let slot = mapped.layers[0].param_mods.slots(ModulationAxis::X)[0]
        .as_ref()
        .unwrap();
    assert_eq!(slot.key, low);
}

/// X turns Levels over and Y sets Intensity on every pass, whichever rows are hidden; each step's
/// note plays before its slots land, so it plays what the step before it set.
#[test]
fn slots_on_levels_and_a_hidden_row_play_without_building_or_searching_the_menu() {
    let mut runner = sequencer();
    super::scan_events::scan_layer(&mut runner, 0);
    grid_tap(&mut runner, 1, 5);
    grid_tap(&mut runner, 6, 2);
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(levels_binding(&runner));
    runner.layers[0].param_mods.slots_mut(ModulationAxis::Y)[0] = Some(intensity_binding(&runner));
    runner.transport.transport = RuntimeTransportState::Playing;
    let step = runner.step_pulses_for_layer(0);
    let pass = |runner: &mut NativeRunner| {
        let mut seen = Vec::new();
        for _ in 0..GRID_WIDTH {
            let messages = internal_pulses(runner, step);
            runner.catch_up_menu();
            let events = super::runner_messages::routed_events(&messages, false);
            for velocity in super::intensity::velocities(&events) {
                seen.push((velocity, shown_rows(runner), row(runner, "intensity")));
            }
        }
        seen
    };
    pass(&mut runner);
    let before = menu_work(&runner);
    let seen = pass(&mut runner);
    assert_eq!(menu_work(&runner), before);
    let low_med_high = (91, LOW_MED_HIGH_ROWS.to_vec(), Some(36));
    let on_off = (96, ON_OFF_ROWS.to_vec(), Some(91));
    assert_eq!(seen, [on_off, low_med_high]);
}

#[test]
fn faders_on_levels_and_a_hidden_row_set_and_show_both() {
    let mut runner = sequencer();
    *runner.fader_target_mut(0, false) = Some(levels_binding(&runner));
    *runner.fader_target_mut(1, false) = Some(intensity_binding(&runner));
    let page = ActivePlayMode::Page(PlayMode::Faders);
    let press_fader = |runner: &mut NativeRunner, column: usize, y: usize| {
        runner.active_play_mode = page;
        grid_tap(runner, column, y);
    };
    press_fader(&mut runner, 0, 7);
    assert_eq!(shown_rows(&runner), LOW_MED_HIGH_ROWS);
    press_fader(&mut runner, 1, 3);
    assert_eq!(row(&runner, "intensity"), Some(54));
    let before = menu_work(&runner);
    let mut leds = vec![LedColor::BLACK; GRID_WIDTH * GRID_HEIGHT];
    runner.apply_play_faders_overlay(&mut leds);
    let bar = (0..GRID_HEIGHT)
        .filter(|y| leds[display_index(1, *y)] == LedColor::GREEN)
        .count();
    assert_eq!(bar, 4, "the hidden row's fader stands at its value");
    assert_eq!(menu_work(&runner), before);
    press_fader(&mut runner, 0, 0);
    assert_eq!(shown_rows(&runner), ON_OFF_ROWS);
    runner.active_play_mode = ActivePlayMode::None;
    assert_eq!(tap(&mut runner, (2, 2)), [54]);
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
        let model = loaded.layers[0].engine.model().unwrap();
        assert_eq!(model.tile_intensity(1, 1), 96);
    }
}
