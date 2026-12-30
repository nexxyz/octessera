use platform_core::AUX_ENCODER_COUNT;
use playback_runtime::HostMessage;
use serde_json::json;
use std::sync::Arc;
use std::time::Instant;

pub enum MidiMessage {
    Realtime {
        bytes: Vec<u8>,
        received_at: Instant,
    },
    ControlChange(playback_runtime::MidiControlChange),
    Note(playback_runtime::MidiNote),
}

pub fn encoder_input_id(index: usize) -> &'static str {
    match index {
        0 => "main",
        1 => "aux1",
        2 => "aux2",
        3 => "aux3",
        _ => "main",
    }
}

pub fn encoder_index(id: &str) -> usize {
    let index = id
        .strip_prefix("encoder_aux_")
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|index| (1..=AUX_ENCODER_COUNT).contains(index))
        .unwrap_or(if id == "encoder_main" { 0 } else { usize::MAX });
    if index == usize::MAX {
        0
    } else {
        index
    }
}

pub fn encoder_turn_message(id: &str, delta: i8) -> HostMessage {
    let index = encoder_index(id);
    HostMessage::DeviceInput {
        input: json!({
            "type": "encoder_turn",
            "delta": delta.clamp(-127, 127),
            "id": encoder_input_id(index)
        }),
        request_snapshot: None,
    }
}

pub fn encoder_release_message(id: &str) -> HostMessage {
    let index = encoder_index(id);
    HostMessage::DeviceInput {
        input: json!({
            "type": "encoder_release",
            "id": encoder_input_id(index)
        }),
        request_snapshot: None,
    }
}

pub fn encoder_press_message(id: &str) -> HostMessage {
    let index = encoder_index(id);
    HostMessage::DeviceInput {
        input: json!({
            "type": "encoder_press",
            "id": encoder_input_id(index)
        }),
        request_snapshot: None,
    }
}

pub fn grid_message(x: usize, y: usize, pressed: bool) -> HostMessage {
    HostMessage::DeviceInput {
        input: json!({
            "type": if pressed { "grid_press" } else { "grid_release" },
            "x": x,
            "y": y
        }),
        request_snapshot: None,
    }
}

pub fn neokey_message(key: u8, pressed: bool) -> Option<HostMessage> {
    let input_type = match key {
        0 => "button_a",
        1 => "button_s",
        2 => "button_shift",
        3 => "button_fn",
        _ => return None,
    };
    Some(HostMessage::DeviceInput {
        input: json!({ "type": input_type, "pressed": pressed }),
        request_snapshot: None,
    })
}

/// Clock, Start, Continue, Stop, Active Sensing, Control Change, pitch bend, pressure and notes pass; everything else
/// stays out.
pub fn midi_input_message(bytes: &[u8]) -> Option<MidiMessage> {
    if bytes
        .iter()
        .any(|byte| matches!(*byte, 0xF8 | 0xFA | 0xFB | 0xFC | 0xFE))
    {
        return Some(MidiMessage::Realtime {
            bytes: bytes.to_vec(),
            received_at: Instant::now(),
        });
    }
    playback_runtime::MidiControlChange::parse(bytes)
        .map(MidiMessage::ControlChange)
        .or_else(|| playback_runtime::MidiNote::parse(bytes).map(MidiMessage::Note))
}

pub(crate) type MidiInputHandler = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

/// The MIDI input callback the host adapter calls, and the receiver the runtime loop drains.
pub(crate) fn midi_input_channel() -> (
    MidiInputHandler,
    crate::runtime_handoff::Receiver<MidiMessage>,
) {
    let (midi_tx, midi_rx) = crate::runtime_handoff::channel::<MidiMessage>();
    let midi_handler = Arc::new(move |bytes: Vec<u8>| {
        if let Some(message) = midi_input_message(&bytes) {
            let _ = midi_tx.send(message);
        }
    });
    (midi_handler, midi_rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neokey_maps_to_native_button_inputs() {
        let expected = ["button_a", "button_s", "button_shift", "button_fn"];
        for (key, expected_type) in expected.into_iter().enumerate() {
            let HostMessage::DeviceInput { input, .. } = neokey_message(key as u8, true).unwrap()
            else {
                panic!("expected device input");
            };
            assert_eq!(input["type"], expected_type);
            assert_eq!(input["pressed"], true);
        }
    }

    #[test]
    fn encoders_map_to_main_and_three_aux_inputs() {
        let ids = [
            ("encoder_main", "main"),
            ("encoder_aux_1", "aux1"),
            ("encoder_aux_2", "aux2"),
            ("encoder_aux_3", "aux3"),
        ];
        for (hardware_id, input_id) in ids {
            let HostMessage::DeviceInput { input, .. } = encoder_turn_message(hardware_id, 1)
            else {
                panic!("expected device input");
            };
            assert_eq!(input["type"], "encoder_turn");
            assert_eq!(input["id"], input_id);
            let HostMessage::DeviceInput { input, .. } = encoder_press_message(hardware_id) else {
                panic!("expected device input");
            };
            assert_eq!(input["type"], "encoder_press");
            assert_eq!(input["id"], input_id);
        }
    }

    #[test]
    fn the_midi_filter_passes_realtime_control_changes_and_notes() {
        assert!(midi_input_message(&[0xF0, 0x7E, 0xF7]).is_none());
        assert!(
            midi_input_message(&[0xA0, 60, 64]).is_none(),
            "poly pressure"
        );
        for bytes in [&[0xE0, 0, 64][..], &[0xD3, 90]] {
            assert!(matches!(
                midi_input_message(bytes),
                Some(MidiMessage::ControlChange(_))
            ));
        }
        let Some(MidiMessage::Note(note)) = midi_input_message(&[0x91, 60, 100]) else {
            panic!("a Note On passes the filter");
        };
        assert_eq!((note.channel, note.note, note.velocity), (1, 60, 100));
        let Some(MidiMessage::Note(note)) = midi_input_message(&[0x80, 60, 30]) else {
            panic!("a Note Off passes the filter");
        };
        assert_eq!((note.channel, note.note, note.velocity), (0, 60, 0));
        for byte in [0xF8, 0xFE] {
            assert!(matches!(
                midi_input_message(&[byte]),
                Some(MidiMessage::Realtime { .. })
            ));
        }
        let Some(MidiMessage::ControlChange(change)) = midi_input_message(&[0xB2, 74, 99]) else {
            panic!("a Control Change passes the filter");
        };
        assert_eq!(
            (change.channel, change.controller, change.value),
            (2, 74, 99)
        );
    }
}
