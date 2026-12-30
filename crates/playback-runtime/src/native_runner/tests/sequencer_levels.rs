//! Sequencer tile levels played through the device: the level each press steps a tile to, playing,
//! paused or stopped, what it sounds like, Main over a held tile, and the overlays that take the press.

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

/// The tile's level on the grid: 0 off, 1 Low, 2 Med, 3 High.
fn level(runner: &NativeRunner, (x, y): (usize, usize)) -> u64 {
    let state = runner.serialized_state_for_layer(0).unwrap();
    let lit = u64::from(lit(runner, (x, y)));
    state["levels"].as_array().map_or(2 * lit, |levels| {
        levels[y * GRID_WIDTH + x].as_u64().unwrap()
    })
}

/// With Note Preview each press sounds the level it steps to; the one that goes off sounds as any
/// dark tile does.
#[test]
fn each_press_steps_the_tile_and_sounds_its_new_level() {
    use RuntimeTransportState::{Paused, Playing, Stopped};
    for transport in [Stopped, Paused, Playing] {
        let mut runner = sequencer();
        set_low_med_high(&mut runner);
        runner.transport.transport = transport.clone();
        let tile = (3, 1);
        for (code, velocity) in [(2, 96), (3, 127), (1, 64), (0, 96), (2, 96)] {
            assert_eq!(press(&mut runner, tile), [velocity], "{transport:?}");
            assert_eq!(level(&runner, tile), code, "{transport:?}");
            release(&mut runner, tile);
            assert_eq!(level(&runner, tile), code, "{transport:?}: at the release");
        }
        runner.layers[0].link.intensity.amount_pct = 50;
        runner.refresh_all_layer_links();
        assert_eq!(press(&mut runner, tile), [64], "Link Intensity scales it");
    }
}

/// Without Note Preview a layer that does not scan lets the note ring over a change of level, and
/// ends it at the step after the press that goes off.
#[test]
fn a_sounding_note_rings_over_a_change_of_level_and_ends_when_its_tile_goes_off() {
    let mut runner = sequencer();
    set_low_med_high(&mut runner);
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    let link = &mut runner.layers[0].link;
    (link.scan_mode, link.note_preview) = (ScanMode::None, false);
    runner.refresh_all_layer_links();
    runner.transport.transport = RuntimeTransportState::Playing;
    let pulses = runner.step_pulses_for_layer(0);
    let mut heard = Vec::<String>::new();
    for _ in 0..4 {
        assert!(press(&mut runner, (3, 2)).is_empty());
        release(&mut runner, (3, 2));
        let step = words(&internal_pulses(&mut runner, pulses), false);
        heard.push(step.iter().map(|word| &word[..1]).collect());
    }
    assert_eq!(heard, ["+", "", "", "-"]);
    assert_eq!(runner.held_keys.held_count(), 0);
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
    let model = runner.layers[0].engine.model().unwrap();
    assert_eq!(model.tile_intensity(0, 0), 50);
}

#[test]
fn in_on_off_a_press_switches_the_tile_off_and_on() {
    let mut runner = sequencer();
    for on in [true, false, true] {
        press(&mut runner, (2, 2));
        assert_eq!(lit(&runner, (2, 2)), on);
        release(&mut runner, (2, 2));
        assert_eq!(lit(&runner, (2, 2)), on);
    }
}

/// Turning Main does the same with a tile held as without: in the menu, on a value being edited,
/// with Shift or Fn down, and in the views over the menu.
#[test]
fn main_over_a_held_tile_does_what_it_does_otherwise() {
    type Setup = fn(&mut NativeRunner);
    let places: [(&str, Setup); 6] = [
        ("menu", |_| {}),
        ("editing", |runner| {
            assert!(runner.menu.focus_item_key("masterVolume"));
            runner.menu.state.editing = true;
        }),
        ("Shift", |runner| {
            device_input(runner, json!({ "type": "button_shift", "pressed": true }));
        }),
        ("Fn", |runner| {
            device_input(runner, json!({ "type": "button_fn", "pressed": true }));
        }),
        ("performance view", |runner| {
            runner.menu.state.stack.clear();
            device_input(runner, json!({ "type": "button_a", "pressed": true }));
            device_input(runner, json!({ "type": "button_a", "pressed": false }));
            assert!(runner.display.performance_view);
        }),
        ("signal view", |runner| {
            assert!(runner.menu.focus_item_key("signal.global"));
            device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
            assert!(runner.display.full_screen_signal.is_some());
        }),
    ];
    for (name, set_up) in places {
        let turned = |hold: bool| {
            let mut runner = sequencer();
            set_low_med_high(&mut runner);
            grid_tap(&mut runner, 3, 1);
            press(&mut runner, (3, 1));
            if !hold {
                release(&mut runner, (3, 1));
            }
            set_up(&mut runner);
            let before = seen(&runner);
            turn_main(&mut runner, 1);
            assert_eq!(level(&runner, (3, 1)), 3, "{name}");
            let after = seen(&runner);
            assert_ne!(after, before, "{name}: Main does something here");
            after
        };
        assert_eq!(turned(true), turned(false), "{name}");
    }
}

/// What a turn of Main can move: the menu, its values, the views, the step and the toast.
fn seen(runner: &NativeRunner) -> String {
    let world = runner.serialized_state_for_layer(0).unwrap();
    format!(
        "{:?} {:?} {:?} {:?} {world}",
        runner.menu.state,
        runner.menu.number_for_key("masterVolume"),
        runner.display.session_visual,
        runner.display.toast.as_ref().map(|toast| &toast.message),
    )
}

/// Shift steps a tile as a plain press does, but where it connects the menu row to X or Y; that and
/// every other overlay that takes the press for itself leaves the level alone.
#[test]
fn a_press_an_overlay_takes_leaves_the_level_alone() {
    let mut runner = sequencer();
    set_low_med_high(&mut runner);
    grid_tap(&mut runner, 0, 3);
    grid_tap(&mut runner, 0, 3);
    grid_tap(&mut runner, 4, 4);
    let hold = |runner: &mut NativeRunner, button: &str, pressed: bool| {
        device_input(runner, json!({ "type": button, "pressed": pressed }));
    };
    hold(&mut runner, "button_shift", true);
    grid_tap(&mut runner, 4, 4);
    grid_tap(&mut runner, 0, 3);
    hold(&mut runner, "button_shift", false);
    assert_eq!(level(&runner, (4, 4)), 3, "Shift");
    assert_eq!(level(&runner, (0, 3)), 3, "Shift on a Y Slot");

    hold(&mut runner, "button_shift", true);
    hold(&mut runner, "button_fn", true);
    grid_tap(&mut runner, 0, 3);
    hold(&mut runner, "button_fn", false);
    hold(&mut runner, "button_shift", false);
    assert_eq!(level(&runner, (0, 3)), 3, "a trigger gate");

    runner.grid_assign = Some(super::super::grid_assign::GridAssign::TriggerProbability(0));
    grid_tap(&mut runner, 0, 3);
    runner.grid_assign = None;
    assert_eq!(level(&runner, (0, 3)), 3, "Trigger Prob.");

    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    grid_tap(&mut runner, 0, 3);
    runner.active_play_mode = ActivePlayMode::None;
    assert_eq!(level(&runner, (0, 3)), 3, "a Play page");
}

#[test]
fn a_layer_switch_over_a_held_tile_leaves_what_its_press_did() {
    let mut runner = sequencer();
    grid_tap(&mut runner, 5, 5);
    press(&mut runner, (5, 5));
    assert!(!lit(&runner, (5, 5)));
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    grid_tap(&mut runner, 0, 3);
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_ne!(runner.active_layer_index, 0);
    release(&mut runner, (5, 5));
    assert!(!lit(&runner, (5, 5)));
}

#[test]
fn the_scan_line_plays_each_tile_at_the_level_it_finds() {
    let mut runner = sequencer();
    set_low_med_high(&mut runner);
    super::scan_events::scan_layer(&mut runner, 0);
    for x in [1, 1, 4, 4, 4] {
        grid_tap(&mut runner, x, 0);
    }
    runner.transport.transport = RuntimeTransportState::Playing;
    let step = runner.step_pulses_for_layer(0);
    let lap = |runner: &mut NativeRunner| {
        let mut events = Vec::new();
        for _ in 0..GRID_WIDTH {
            let messages = internal_pulses(runner, step);
            events.extend(super::runner_messages::routed_events(&messages, false));
        }
        velocities(&events)
    };
    assert_eq!(lap(&mut runner), [127, 64]);
    grid_tap(&mut runner, 1, 0);
    grid_tap(&mut runner, 4, 0);
    assert_eq!(lap(&mut runner), [64], "High stepped to Low, Low to off");
}
