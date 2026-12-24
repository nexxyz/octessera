use super::*;
use serde_json::json;

fn input_of(input: KeyboardInput) -> Value {
    match input {
        KeyboardInput::EncoderTurn { id, delta } => json!({
            "type": "encoder_turn",
            "delta": delta,
            "id": encoder_input_id(id)
        }),
        KeyboardInput::EncoderPress { id } => {
            json!({ "type": "encoder_press", "id": encoder_input_id(id) })
        }
        KeyboardInput::EncoderRelease { id } => {
            json!({ "type": "encoder_release", "id": encoder_input_id(id) })
        }
        KeyboardInput::ButtonA(pressed) => json!({ "type": "button_a", "pressed": pressed }),
        KeyboardInput::ButtonS(pressed) => json!({ "type": "button_s", "pressed": pressed }),
        KeyboardInput::ButtonShift(pressed) => {
            json!({ "type": "button_shift", "pressed": pressed })
        }
        KeyboardInput::ButtonFn(pressed) => json!({ "type": "button_fn", "pressed": pressed }),
        KeyboardInput::Grid { x, y, pressed } => json!({
            "type": if pressed { "grid_press" } else { "grid_release" },
            "x": x,
            "y": y
        }),
    }
}

const fn aux(encoder: u8, slot: u8) -> KeyboardKey {
    KeyboardKey::Aux { encoder, slot }
}

const fn grid(column: u8, row: u8) -> KeyboardKey {
    KeyboardKey::Grid { column, row }
}

fn press(state: &mut KeyboardState, key: KeyboardKey, value: i32) -> Option<KeyboardInput> {
    let prepared = state.prepare(key, value)?;
    state.commit(prepared);
    prepared.input
}

fn encoder_input_id(id: &str) -> &str {
    match id {
        "encoder_main" => "main",
        "encoder_aux_1" => "aux1",
        "encoder_aux_2" => "aux2",
        "encoder_aux_3" => "aux3",
        _ => panic!("unexpected encoder id"),
    }
}

#[test]
fn usb_host_keyboard_mapping_matches_native_input_contract() {
    let expected = [
        (
            KeyboardKey::Left,
            1,
            json!({ "type": "encoder_turn", "delta": -1, "id": "main" }),
        ),
        (
            KeyboardKey::Up,
            1,
            json!({ "type": "encoder_turn", "delta": -1, "id": "main" }),
        ),
        (
            KeyboardKey::Right,
            1,
            json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        ),
        (
            KeyboardKey::Down,
            1,
            json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        ),
        (
            aux(1, 0),
            1,
            json!({ "type": "encoder_turn", "delta": -1, "id": "aux1" }),
        ),
        (
            aux(1, 1),
            1,
            json!({ "type": "encoder_press", "id": "aux1" }),
        ),
        (
            aux(1, 2),
            1,
            json!({ "type": "encoder_turn", "delta": 1, "id": "aux1" }),
        ),
        (
            aux(2, 0),
            1,
            json!({ "type": "encoder_turn", "delta": -1, "id": "aux2" }),
        ),
        (
            aux(2, 1),
            1,
            json!({ "type": "encoder_press", "id": "aux2" }),
        ),
        (
            aux(2, 2),
            1,
            json!({ "type": "encoder_turn", "delta": 1, "id": "aux2" }),
        ),
        (
            aux(3, 0),
            1,
            json!({ "type": "encoder_turn", "delta": -1, "id": "aux3" }),
        ),
        (
            aux(3, 1),
            1,
            json!({ "type": "encoder_press", "id": "aux3" }),
        ),
        (
            aux(3, 2),
            1,
            json!({ "type": "encoder_turn", "delta": 1, "id": "aux3" }),
        ),
        (
            KeyboardKey::KeypadEnter,
            1,
            json!({ "type": "encoder_press", "id": "main" }),
        ),
        (
            KeyboardKey::Enter,
            1,
            json!({ "type": "encoder_press", "id": "main" }),
        ),
        (
            KeyboardKey::Backspace,
            1,
            json!({ "type": "button_a", "pressed": true }),
        ),
        (
            KeyboardKey::Backspace,
            0,
            json!({ "type": "button_a", "pressed": false }),
        ),
        (
            KeyboardKey::Escape,
            1,
            json!({ "type": "button_a", "pressed": true }),
        ),
        (
            KeyboardKey::Space,
            1,
            json!({ "type": "button_s", "pressed": true }),
        ),
        (
            KeyboardKey::Space,
            0,
            json!({ "type": "button_s", "pressed": false }),
        ),
        (
            KeyboardKey::LeftShift,
            1,
            json!({ "type": "button_shift", "pressed": true }),
        ),
        (
            KeyboardKey::LeftShift,
            0,
            json!({ "type": "button_shift", "pressed": false }),
        ),
        (
            KeyboardKey::LeftControl,
            1,
            json!({ "type": "button_fn", "pressed": true }),
        ),
        (
            KeyboardKey::LeftControl,
            0,
            json!({ "type": "button_fn", "pressed": false }),
        ),
    ];
    for (key, value, expected) in expected {
        assert_eq!(map_key_event(key, value).map(input_of), Some(expected));
    }
}

#[test]
fn arrows_repeat_and_edge_controls_suppress_repeat() {
    for (key, id, delta) in [
        (KeyboardKey::Left, "encoder_main", -1),
        (KeyboardKey::Right, "encoder_main", 1),
        (aux(1, 0), "encoder_aux_1", -1),
        (aux(1, 2), "encoder_aux_1", 1),
        (aux(2, 0), "encoder_aux_2", -1),
        (aux(2, 2), "encoder_aux_2", 1),
        (aux(3, 0), "encoder_aux_3", -1),
        (aux(3, 2), "encoder_aux_3", 1),
    ] {
        assert_eq!(
            map_key_event(key, 2),
            Some(KeyboardInput::EncoderTurn { id, delta })
        );
    }
    for key in [
        KeyboardKey::Enter,
        KeyboardKey::KeypadEnter,
        aux(1, 1),
        aux(2, 1),
        aux(3, 1),
        KeyboardKey::Backspace,
        KeyboardKey::Space,
        KeyboardKey::LeftShift,
        KeyboardKey::LeftControl,
    ] {
        assert_eq!(map_key_event(key, 2), None);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn evdev_codes_play_the_map_shared_with_the_simulator() {
    use ::evdev::KeyCode;
    let map: Value =
        serde_json::from_str(include_str!("../../../../resources/keyboard-map.json")).unwrap();
    let mapped_key = |entry: &Value| {
        let name = entry["evdev"].as_str().unwrap();
        super::evdev::keyboard_key(name.parse::<KeyCode>().unwrap().code())
    };
    let keys = map["keys"].as_array().unwrap();
    for entry in keys {
        let key = mapped_key(entry).unwrap_or_else(|| panic!("{entry} is not mapped"));
        let mut state = KeyboardState::default();
        let input = press(&mut state, key, 1).map_or(Value::Null, input_of);
        assert_eq!(input, entry["input"], "{entry}");
        if let Some(expected) = entry.get("leftAltInput") {
            let mut state = KeyboardState::default();
            press(&mut state, KeyboardKey::LeftAlt, 1);
            assert_eq!(
                press(&mut state, key, 1).map(input_of).as_ref(),
                Some(expected)
            );
        }
    }
    for entry in map["unmapped"].as_array().unwrap() {
        assert_eq!(mapped_key(entry), None, "{entry}");
    }
    assert_eq!(super::worker::required_keys().count() + 1, keys.len());
    for key in super::worker::required_keys().chain([KeyboardKey::KeypadEnter]) {
        let code = super::evdev::evdev_key(key).code();
        assert_eq!(super::evdev::keyboard_key(code), Some(key));
    }
}

#[test]
fn grid_keys_press_bottom_half_plain_and_top_half_with_left_alt() {
    let mut state = KeyboardState::default();
    assert_eq!(
        press(&mut state, grid(0, 0), 1),
        Some(KeyboardInput::Grid {
            x: 0,
            y: 0,
            pressed: true
        })
    );
    assert_eq!(press(&mut state, KeyboardKey::LeftAlt, 1), None);
    assert_eq!(
        press(&mut state, grid(7, 3), 1),
        Some(KeyboardInput::Grid {
            x: 7,
            y: 7,
            pressed: true
        })
    );
    assert_eq!(press(&mut state, KeyboardKey::LeftAlt, 0), None);
    assert_eq!(
        press(&mut state, grid(3, 2), 1),
        Some(KeyboardInput::Grid {
            x: 3,
            y: 2,
            pressed: true
        })
    );
}

#[test]
fn grid_release_goes_to_the_pressed_tile_after_alt_changes() {
    let mut state = KeyboardState::default();
    press(&mut state, grid(1, 1), 1);
    press(&mut state, KeyboardKey::LeftAlt, 1);
    assert_eq!(
        press(&mut state, grid(1, 1), 0),
        Some(KeyboardInput::Grid {
            x: 1,
            y: 1,
            pressed: false
        })
    );
    press(&mut state, grid(2, 0), 1);
    press(&mut state, KeyboardKey::LeftAlt, 0);
    assert_eq!(
        press(&mut state, grid(2, 0), 0),
        Some(KeyboardInput::Grid {
            x: 2,
            y: 4,
            pressed: false
        })
    );
    assert_eq!(state.prepare(grid(2, 0), 0), None);
}

#[test]
fn grid_key_repeat_is_ignored() {
    let mut state = KeyboardState::default();
    press(&mut state, grid(4, 3), 1);
    assert_eq!(state.prepare(grid(4, 3), 2), None);
    assert_eq!(state.prepare(grid(4, 3), 1), None);
}

#[test]
fn keyboard_grid_press_sends_the_neotrellis_grid_message() {
    let device_input = |message| match message {
        HostMessage::DeviceInput { input, .. } => input,
        _ => panic!("grid input is device input"),
    };
    let mut state = KeyboardState::default();
    press(&mut state, KeyboardKey::LeftAlt, 1);
    let pressed = press(&mut state, grid(5, 2), 1).unwrap();
    assert_eq!(
        device_input(host_message(pressed)),
        device_input(crate::input::grid_message(5, 6, true))
    );
    let released = press(&mut state, grid(5, 2), 0).unwrap();
    assert_eq!(
        device_input(host_message(released)),
        device_input(crate::input::grid_message(5, 6, false))
    );
}

#[test]
fn aux_clicks_emit_once_until_release_and_clear_on_cleanup() {
    for (key, id) in [
        (aux(1, 1), "encoder_aux_1"),
        (aux(2, 1), "encoder_aux_2"),
        (aux(3, 1), "encoder_aux_3"),
    ] {
        let mut state = KeyboardState::default();
        let pressed = state.prepare(key, 1).unwrap();
        assert_eq!(pressed.input, Some(KeyboardInput::EncoderPress { id }));
        state.commit(pressed);
        assert!(state.prepare(key, 2).is_none());
        let released = state.prepare(key, 0).unwrap();
        assert_eq!(released.input, Some(KeyboardInput::EncoderRelease { id }));
        state.commit(released);
        assert_eq!(state.prepare(key, 0), None);
        assert_eq!(
            state.prepare(key, 1).unwrap().input,
            Some(KeyboardInput::EncoderPress { id })
        );

        let (input_tx, input_rx) = crate::runtime_handoff::channel();
        state.commit(state.prepare(key, 1).unwrap());
        assert!(release_held_inputs(&mut state, &input_tx));
        assert!(release_held_inputs(&mut state, &input_tx));
        let HostMessage::DeviceInput { input, .. } = input_rx.try_recv().unwrap() else {
            panic!("cleanup should release the held encoder key");
        };
        assert_eq!(input["type"], "encoder_release");
        assert!(input_rx.try_recv().is_err());
        assert_eq!(
            state.prepare(key, 1).unwrap().input,
            Some(KeyboardInput::EncoderPress { id })
        );
    }
}

#[test]
fn shift_space_keeps_shift_and_space_order_and_meaning() {
    let mut state = KeyboardState::default();
    let shift = state.prepare(KeyboardKey::LeftShift, 1).unwrap();
    assert_eq!(shift.input, Some(KeyboardInput::ButtonShift(true)));
    state.commit(shift);
    let space = state.prepare(KeyboardKey::Space, 1).unwrap();
    assert_eq!(space.input, Some(KeyboardInput::ButtonS(true)));
}

#[test]
fn held_release_order_is_stable_and_clears_once() {
    let mut state = KeyboardState::default();
    for key in [
        KeyboardKey::Backspace,
        grid(6, 1),
        KeyboardKey::Space,
        aux(1, 1),
        aux(2, 1),
        aux(3, 1),
        KeyboardKey::LeftShift,
        KeyboardKey::LeftAlt,
        grid(0, 3),
        KeyboardKey::LeftControl,
    ] {
        let prepared = state.prepare(key, 1).unwrap();
        state.commit(prepared);
    }
    assert_eq!(
        state.held_releases(),
        vec![
            KeyboardInput::Grid {
                x: 6,
                y: 1,
                pressed: false
            },
            KeyboardInput::Grid {
                x: 0,
                y: 7,
                pressed: false
            },
            KeyboardInput::EncoderRelease {
                id: "encoder_aux_1"
            },
            KeyboardInput::EncoderRelease {
                id: "encoder_aux_2"
            },
            KeyboardInput::EncoderRelease {
                id: "encoder_aux_3"
            },
            KeyboardInput::ButtonA(false),
            KeyboardInput::ButtonS(false),
            KeyboardInput::ButtonShift(false),
            KeyboardInput::ButtonFn(false),
        ]
    );
    state.clear();
    assert!(state.held_releases().is_empty());
    assert_eq!(
        state.prepare(grid(0, 3), 1).unwrap().input,
        Some(KeyboardInput::Grid {
            x: 0,
            y: 3,
            pressed: true
        })
    );
}

#[test]
fn duplicate_modifier_keys_release_only_after_both_are_up() {
    let mut state = KeyboardState::default();
    state.commit(state.prepare(KeyboardKey::LeftShift, 1).unwrap());
    assert_eq!(
        state.prepare(KeyboardKey::RightShift, 1).unwrap().input,
        None
    );
    state.commit(state.prepare(KeyboardKey::RightShift, 1).unwrap());
    let release = state.prepare(KeyboardKey::LeftShift, 0).unwrap();
    assert_eq!(release.input, None);
    state.commit(release);
    assert_eq!(
        state.prepare(KeyboardKey::RightShift, 0).unwrap().input,
        Some(KeyboardInput::ButtonShift(false))
    );
}

#[test]
fn enter_and_keypad_enter_click_main_once_until_both_are_up() {
    let pressed = Some(KeyboardInput::EncoderPress { id: "encoder_main" });
    let released = Some(KeyboardInput::EncoderRelease { id: "encoder_main" });
    for (first, second) in [
        (KeyboardKey::Enter, KeyboardKey::KeypadEnter),
        (KeyboardKey::KeypadEnter, KeyboardKey::Enter),
    ] {
        let mut state = KeyboardState::default();
        assert_eq!(press(&mut state, first, 1), pressed);
        assert_eq!(press(&mut state, second, 1), None);
        assert_eq!(state.held_releases(), Vec::from_iter(released));
        assert_eq!(press(&mut state, first, 0), None);
        assert_eq!(press(&mut state, second, 0), released);
        assert_eq!(press(&mut state, first, 1), pressed);
    }
}
