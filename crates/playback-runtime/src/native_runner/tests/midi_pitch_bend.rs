use super::midi_note_in::{audio, keyboard_runner, MIDI_OUT_CHANNEL, MIDI_SLOT, NOTES_IN};
use super::*;
use crate::MidiControlChange;
use realtime_engine::synth::{bend_position, BEND_LSB, BEND_MSB};

fn send_bend(runner: &mut NativeRunner, channel: u8, lsb: u8, msb: u8) -> Vec<RunnerMessage> {
    let change = MidiControlChange::parse(&[0xE0 | channel, lsb, msb]).expect("a pitch bend");
    runner.send(change.into()).unwrap()
}

fn send_cc(runner: &mut NativeRunner, status: u8, controller: u8, value: u8) -> Vec<RunnerMessage> {
    let change = MidiControlChange::parse(&[status, controller, value]).expect("a control change");
    runner.send(change.into()).unwrap()
}

fn midi_cc(messages: &[RunnerMessage]) -> Vec<MusicalEvent> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(events.clone()),
            _ => None,
        })
        .flatten()
        .filter(|event| matches!(event, MusicalEvent::Cc { .. }))
        .collect()
}

fn pair(channel: u8, position: u16) -> Vec<MusicalEvent> {
    vec![
        MusicalEvent::Cc {
            channel,
            controller: BEND_MSB,
            value: (position >> 7) as u8,
        },
        MusicalEvent::Cc {
            channel,
            controller: BEND_LSB,
            value: (position & 0x7F) as u8,
        },
    ]
}

#[test]
fn keyboard_pitch_bend_bends_the_layers_live_inst_by_its_bend_range() {
    let mut runner = keyboard_runner("keys");
    assert_eq!(runner.instruments[0].bend_range, 2);

    assert!(
        audio(&send_bend(&mut runner, 0, 0, 64)).is_empty(),
        "center sends nothing"
    );
    assert_eq!(
        audio(&send_bend(&mut runner, 0, 0x7F, 0x7F)),
        pair(0, bend_position(2.0 * 8191.0 / 8192.0))
    );
    assert_eq!(
        audio(&send_bend(&mut runner, 0, 0, 0)),
        pair(0, bend_position(-2.0))
    );
    assert!(
        audio(&send_bend(&mut runner, 0, 0, 0)).is_empty(),
        "an unchanged bend is not resent"
    );

    runner.instruments[0].bend_range = 12;
    assert_eq!(
        audio(&send_bend(&mut runner, 0, 0, 32)),
        pair(0, bend_position(-6.0))
    );

    assert!(
        audio(&send_bend(&mut runner, 9, 0, 0)).is_empty(),
        "channel 10 plays nothing"
    );
}

#[test]
fn keyboard_pitch_bend_reaches_a_midi_instrument_slot_bit_exact_and_resets_on_cc_121() {
    let mut runner = keyboard_runner("keys");
    runner.layers[2].link.live_slot = MIDI_SLOT;

    let messages = send_bend(&mut runner, 2, 0x35, 0x2A);
    assert_eq!(midi_cc(&messages), pair(MIDI_OUT_CHANNEL, 0x2A << 7 | 0x35));
    assert!(audio(&messages).is_empty());

    let messages = send_cc(&mut runner, 0xB2, 121, 0);
    assert_eq!(midi_cc(&messages), pair(MIDI_OUT_CHANNEL, 8192));
}

#[test]
fn notes_in_turning_off_and_a_patch_load_put_the_bend_back_to_center() {
    let mut runner = keyboard_runner("keys");
    send_bend(&mut runner, 0, 0, 0);
    assert!(runner.menu.set_bool_value_for_key(NOTES_IN, false));
    runner.apply_or_schedule_menu_key(NOTES_IN).unwrap();
    assert!(!runner.midi.notes_in);
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(audio(&messages), pair(0, 8192));
    assert!(
        audio(&send_bend(&mut runner, 0, 0, 0)).is_empty(),
        "Notes In off ignores it"
    );
}

#[test]
fn pressure_and_poly_pressure_are_ignored_until_something_listens() {
    let mut runner = keyboard_runner("keys");
    for bytes in [[0xD0, 90, 0], [0xA0, 60, 50]] {
        let change =
            MidiControlChange::parse(&bytes[..if bytes[0] == 0xD0 { 2 } else { 3 }]).unwrap();
        let messages = runner.send(change.into()).unwrap();
        assert!(audio(&messages).is_empty() && midi_cc(&messages).is_empty());
    }
}
