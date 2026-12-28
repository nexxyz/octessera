use super::midi_note_in::{audio, keyboard_runner, send_note};
use super::*;
use crate::native_runner::led_color::LedColor;

fn input(runner: &mut NativeRunner, input: Value) {
    device_input(runner, input);
}

fn press(runner: &mut NativeRunner, x: usize, y: usize) {
    input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
}

fn gate_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for button in ["button_shift", "button_fn"] {
        input(&mut runner, json!({ "type": button, "pressed": true }));
    }
    press(&mut runner, GRID_WIDTH - 1, 4);
    for button in ["button_fn", "button_shift"] {
        input(&mut runner, json!({ "type": button, "pressed": false }));
    }
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::TriggerGate)
    );
    runner
}

fn modes(runner: &NativeRunner) -> Vec<&str> {
    runner
        .layers
        .iter()
        .map(|layer| &layer.link)
        .map(|layer| layer.trigger_probability_mode.wire_name())
        .collect()
}

#[test]
fn bottom_row_right_tiles_set_every_layer() {
    let mut runner = gate_runner();
    runner.select_layer_behavior(2, "none").unwrap();
    let empty = (0..GRID_HEIGHT)
        .map(|layer| runner.layer_is_empty(layer))
        .collect::<Vec<_>>();
    assert!(empty.contains(&true) && empty.contains(&false));
    let before = modes(&runner)
        .iter()
        .map(|mode| mode.to_string())
        .collect::<Vec<_>>();
    for (x, mode) in [(5, "zero"), (6, "custom"), (7, "full"), (5, "zero")] {
        press(&mut runner, x, 0);
        let expected = (0..GRID_HEIGHT)
            .map(|layer| if empty[layer] { &before[layer] } else { mode })
            .collect::<Vec<_>>();
        assert_eq!(modes(&runner), expected, "tile ({x}, 0)");
    }
}

#[test]
fn left_columns_set_one_layer_and_unlit_tiles_do_nothing() {
    let mut runner = gate_runner();
    press(&mut runner, 0, 3);
    let expected = modes(&runner)
        .iter()
        .map(|mode| mode.to_string())
        .collect::<Vec<_>>();
    assert_eq!(expected[3], "zero");
    assert_eq!(expected.iter().filter(|mode| *mode == "zero").count(), 1);
    for (x, y) in [(3, 0), (4, 0), (3, 2), (5, 3), (6, 1), (7, 7)] {
        press(&mut runner, x, y);
        assert_eq!(modes(&runner), expected, "tile ({x}, {y})");
    }
}

#[test]
fn the_page_shows_each_layer_mode_a_loaded_patch_saved() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["layers"][4]["link"]["triggerProbabilityMode"] = json!("zero");
    payload["runtimeConfig"]["layers"][1]["link"]["triggerProbabilityMode"] = json!("custom");
    runner.apply_config_payload(payload).unwrap();
    for button in ["button_shift", "button_fn"] {
        input(&mut runner, json!({ "type": button, "pressed": true }));
    }
    press(&mut runner, GRID_WIDTH - 1, 4);
    for button in ["button_fn", "button_shift"] {
        input(&mut runner, json!({ "type": button, "pressed": false }));
    }
    let leds = led_tiles(&runner.snapshot().unwrap());
    let led = |x: usize, y: usize| {
        let tile = &leds[display_index(x, y)];
        [tile["r"].as_u64(), tile["g"].as_u64(), tile["b"].as_u64()]
            .map(|channel| u8::try_from(channel.unwrap()).unwrap())
    };
    let bright = |color: LedColor| [color.r, color.g, color.b];
    assert_eq!(led(0, 4), bright(LedColor::MAGENTA), "L5 sleeps at 0%");
    assert_eq!(led(1, 1), bright(LedColor::YELLOW), "L2 plays custom");
    assert_eq!(led(2, 0), bright(LedColor::GREEN), "L1 plays 100%");
}

fn shift_fn_toggle(runner: &mut NativeRunner, layer: usize) {
    input(
        runner,
        json!({ "type": "button_combined_modifier", "pressed": true }),
    );
    press(runner, 0, layer);
    input(
        runner,
        json!({ "type": "button_combined_modifier", "pressed": false }),
    );
}

#[test]
fn shift_fn_reopens_the_mode_a_layer_had_however_its_gate_closed() {
    let mut runner = gate_runner();
    press(&mut runner, 1, 2);
    press(&mut runner, 0, 2);
    assert_eq!(modes(&runner)[2], "zero", "page column closes L3");
    shift_fn_toggle(&mut runner, 2);
    assert_eq!(modes(&runner)[2], "custom", "Shift+Fn reopens custom");

    press(&mut runner, 6, 0);
    press(&mut runner, 5, 0);
    shift_fn_toggle(&mut runner, 4);
    assert_eq!(modes(&runner)[4], "custom", "after the all-layer tile");

    let key = "layers.3.link.triggerProbabilityMode";
    runner.menu.set_enum_value_for_key(key, "zero");
    runner.apply_or_schedule_menu_key(key).unwrap();
    assert_eq!(modes(&runner)[3], "zero");
    shift_fn_toggle(&mut runner, 3);
    assert_eq!(modes(&runner)[3], "custom", "after the menu");
}

fn note_offs(messages: &[RunnerMessage]) -> Vec<u8> {
    audio(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOff { note, .. } => Some(note),
            _ => None,
        })
        .collect()
}

fn note_ons(messages: &[RunnerMessage]) -> Vec<u8> {
    audio(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some(note),
            _ => None,
        })
        .collect()
}

fn close_by_shift_fn(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(
        runner,
        json!({ "type": "button_combined_modifier", "pressed": true }),
    );
    let mut out = device_input(runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    out.extend(device_input(
        runner,
        json!({ "type": "grid_release", "x": 0, "y": 0 }),
    ));
    out.extend(device_input(
        runner,
        json!({ "type": "button_combined_modifier", "pressed": false }),
    ));
    out
}

fn close_by_menu(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let key = "layers.0.link.triggerProbabilityMode";
    runner.menu.set_enum_value_for_key(key, "zero");
    runner.apply_or_schedule_menu_key(key).unwrap();
    runner.messages_without_snapshot().unwrap()
}

/// A closing Trigger Gate never touches Notes In keys: a key held down keeps sounding until its own
/// key-up, on Shift+Fn and the Mode row alike, and a new key plays while the gate is shut.
#[test]
fn a_held_notes_in_key_outlasts_a_closing_gate_until_its_key_up() {
    for close in [close_by_shift_fn, close_by_menu] {
        let mut runner = keyboard_runner("keys");
        runner.transport.transport = RuntimeTransportState::Playing;
        assert_eq!(note_ons(&send_note(&mut runner, [0x90, 60, 100])), [60]);
        let closed = close(&mut runner);
        assert_eq!(
            runner.layers[0].link.trigger_probability_mode,
            TriggerProbabilityMode::Zero
        );
        assert!(note_offs(&closed).is_empty(), "{closed:?}");
        assert_eq!(note_ons(&send_note(&mut runner, [0x90, 64, 100])), [64]);
        assert_eq!(note_offs(&send_note(&mut runner, [0x80, 60, 0])), [60]);
        assert_eq!(note_offs(&send_note(&mut runner, [0x80, 64, 0])), [64]);
    }
}

#[test]
fn a_finger_key_still_ends_when_the_gate_closes() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.live_slot = 0;
    send_note(&mut runner, [0x90, 60, 100]);
    let down = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 3 }));
    let finger = note_ons(&down);
    assert_eq!(finger.len(), 1, "{down:?}");
    let closed = close_by_menu(&mut runner);
    assert_eq!(note_offs(&closed), finger, "only the finger's key ends");
}

/// The gate spares what a keyboard key holds, not what struck it last: the very note a finger
/// struck again sounds on until the key-up.
#[test]
fn a_keyboard_keys_note_a_finger_struck_again_outlasts_a_closing_gate() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.live_slot = 0;
    let tile = json!({ "type": "grid_press", "x": 3, "y": 3 });
    let [pitch] = note_ons(&device_input(&mut runner, tile.clone()))[..] else {
        panic!("the tile plays one note");
    };
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 3 }),
    );
    send_note(&mut runner, [0x90, pitch, 100]);
    device_input(&mut runner, tile);
    let closed = close_by_menu(&mut runner);
    assert!(note_offs(&closed).is_empty(), "{closed:?}");
    assert_eq!(
        note_offs(&send_note(&mut runner, [0x80, pitch, 0])),
        [pitch]
    );
}

/// A Notes In key held through a closing gate keeps arpeggiating until its key-up.
#[test]
fn a_held_notes_in_key_keeps_arpeggiating_through_a_closing_gate() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.arp.mode = ArpMode::Up;
    send_note(&mut runner, [0x90, 60, 100]);
    internal_pulses(&mut runner, 24);
    close_by_menu(&mut runner);
    let turns = note_ons(&internal_pulses(&mut runner, 48));
    assert!(
        !turns.is_empty() && turns.iter().all(|note| *note == 60),
        "{turns:?}"
    );
    send_note(&mut runner, [0x80, 60, 0]);
    internal_pulses(&mut runner, 24);
    assert!(note_ons(&internal_pulses(&mut runner, 48)).is_empty());
}

/// Shift + press sets every layer with a behavior to the pressed tile's mode, in one press.
#[test]
fn shift_and_a_press_set_every_layer() {
    let mut runner = gate_runner();
    runner.select_layer_behavior(2, "none").unwrap();
    let empty = modes(&runner)[2].to_owned();
    let toast = |runner: &NativeRunner| runner.display.toast.as_ref().unwrap().message.clone();
    for (x, mode, label) in [
        (1, "custom", "All gates Custom"),
        (0, "zero", "All gates 0%"),
        (2, "full", "All gates 100%"),
    ] {
        held(&mut runner, "button_shift", |runner| press(runner, x, 1));
        let expected = (0..GRID_HEIGHT).map(|layer| match runner.layer_is_empty(layer) {
            true => empty.as_str(),
            false => mode,
        });
        assert_eq!(modes(&runner), expected.collect::<Vec<_>>());
        assert_eq!(toast(&runner), label);
    }
    held(&mut runner, "button_shift", |runner| press(runner, 0, 2));
    assert!(
        !modes(&runner).contains(&"zero"),
        "an empty layer's tile is dark"
    );
}
