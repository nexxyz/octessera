//! Controls Notes Thru passed on go back to 0 on the channel a change leaves, as the keys do.

use super::midi_note_in::{keyboard_runner, MIDI_OUT_CHANNEL, MIDI_SLOT};
use super::*;
use crate::MidiControlChange;

#[test]
fn a_live_inst_channel_or_type_change_puts_the_forwarded_wheel_and_pedal_back_at_0() {
    for key in [
        "layers.2.link.liveInst".to_string(),
        format!("instruments.{MIDI_SLOT}.midi.channel"),
        format!("instruments.{MIDI_SLOT}.type"),
    ] {
        let mut runner = keyboard_runner("keys");
        runner.layers[2].link.live_slot = MIDI_SLOT;
        for (controller, value) in [(1, 77), (64, 127)] {
            let change = MidiControlChange::parse(&[0xB2, controller, value]).unwrap();
            runner.send(change.into()).unwrap();
        }
        runner.edit_menu_key(&key, 1).unwrap();
        let rested: Vec<_> = runner
            .messages_without_snapshot()
            .unwrap()
            .into_iter()
            .filter_map(|message| match message {
                RunnerMessage::MidiEvents { events } => Some(events),
                _ => None,
            })
            .flatten()
            .filter(|event| {
                matches!(
                    event,
                    MusicalEvent::Cc {
                        channel: MIDI_OUT_CHANNEL,
                        controller: 1 | 64,
                        value: 0
                    }
                )
            })
            .collect();
        assert_eq!(rested.len(), 2, "{key}: {rested:?}");
    }
}
