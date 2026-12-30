use super::midi_note_in::{audio, keyboard_runner, MIDI_OUT_CHANNEL, MIDI_SLOT, NOTES_IN};
use super::*;
use crate::MidiControlChange;
use realtime_engine::synth::{
    bend_position, BEND_LSB, BEND_MSB, OUT_CHANNEL_PRESSURE, OUT_POLY_KEY, OUT_POLY_PRESSURE,
};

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
fn keyboard_pitch_bend_bends_the_layers_tile_on_inst_by_its_bend_range() {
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
    runner.layers[2].link.activate.slot = MIDI_SLOT;

    let messages = send_bend(&mut runner, 2, 0x35, 0x2A);
    assert_eq!(midi_cc(&messages), pair(MIDI_OUT_CHANNEL, 0x2A << 7 | 0x35));
    assert!(audio(&messages).is_empty());

    let messages = send_cc(&mut runner, 0xB2, 121, 0);
    assert_eq!(midi_cc(&messages), pair(MIDI_OUT_CHANNEL, 8192));
}

#[test]
fn keyboard_pitch_bend_reaches_a_midi_instrument_slot_only_with_notes_thru_on() {
    let mut runner = keyboard_runner("keys");
    runner.layers[2].link.activate.slot = MIDI_SLOT;
    let thru = |runner: &mut NativeRunner, on: bool| {
        runner.menu.set_bool_value_for_key("midi.notesThru", on);
        runner.apply_or_schedule_menu_key("midi.notesThru").unwrap();
        assert_eq!(runner.midi.notes_thru, on);
        runner.messages_without_snapshot().unwrap()
    };
    thru(&mut runner, false);

    let messages = send_bend(&mut runner, 2, 0x35, 0x2A);
    assert!(midi_cc(&messages).is_empty(), "{messages:?}");

    let messages = thru(&mut runner, true);
    assert_eq!(midi_cc(&messages), pair(MIDI_OUT_CHANNEL, 0x2A << 7 | 0x35));
    let messages = send_bend(&mut runner, 2, 0x00, 0x50);
    assert_eq!(midi_cc(&messages), pair(MIDI_OUT_CHANNEL, 0x50 << 7));
    let messages = thru(&mut runner, false);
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

#[test]
fn notes_thru_forwards_mod_wheel_sustain_and_pressure_to_the_layers_midi_inst_channel() {
    let mut runner = keyboard_runner("keys");
    runner.layers[2].link.activate.slot = MIDI_SLOT;
    let out = |controller, value| MusicalEvent::Cc {
        channel: MIDI_OUT_CHANNEL,
        controller,
        value,
    };
    assert_eq!(
        midi_cc(&send_cc(&mut runner, 0xB2, 1, 77)),
        vec![out(1, 77)]
    );
    assert_eq!(
        midi_cc(&send_cc(&mut runner, 0xB2, 64, 127)),
        vec![out(64, 127)]
    );
    let pressure = runner
        .send(MidiControlChange::parse(&[0xD2, 90]).unwrap().into())
        .unwrap();
    assert_eq!(midi_cc(&pressure), vec![out(OUT_CHANNEL_PRESSURE, 90)]);
    let poly = runner
        .send(MidiControlChange::parse(&[0xA2, 60, 50]).unwrap().into())
        .unwrap();
    assert_eq!(
        midi_cc(&poly),
        vec![out(OUT_POLY_KEY, 60), out(OUT_POLY_PRESSURE, 50)]
    );

    runner.midi.notes_thru = false;
    assert!(midi_cc(&send_cc(&mut runner, 0xB2, 1, 10)).is_empty());
}

#[test]
fn notes_thru_turning_off_puts_the_forwarded_controls_not_at_rest_back_to_0() {
    let mut runner = keyboard_runner("keys");
    runner.layers[2].link.activate.slot = MIDI_SLOT;
    let out = |controller, value| MusicalEvent::Cc {
        channel: MIDI_OUT_CHANNEL,
        controller,
        value,
    };
    send_cc(&mut runner, 0xB2, 1, 77);
    send_cc(&mut runner, 0xB2, 1, 0);
    send_cc(&mut runner, 0xB2, 64, 127);
    runner
        .send(MidiControlChange::parse(&[0xD2, 90]).unwrap().into())
        .unwrap();

    runner.menu.set_bool_value_for_key("midi.notesThru", false);
    runner.apply_or_schedule_menu_key("midi.notesThru").unwrap();
    let released = midi_cc(&runner.messages_without_snapshot().unwrap());
    assert!(released.contains(&out(64, 0)), "{released:?}");
    assert!(
        released.contains(&out(OUT_CHANNEL_PRESSURE, 0)),
        "{released:?}"
    );
    assert!(
        !released.contains(&out(1, 0)),
        "the wheel was at rest: {released:?}"
    );

    runner.menu.set_bool_value_for_key("midi.notesThru", true);
    runner.apply_or_schedule_menu_key("midi.notesThru").unwrap();
    runner.messages_without_snapshot().unwrap();
    runner.menu.set_bool_value_for_key("midi.notesThru", false);
    runner.apply_or_schedule_menu_key("midi.notesThru").unwrap();
    let again = midi_cc(&runner.messages_without_snapshot().unwrap());
    assert!(
        !again.iter().any(|event| matches!(
            event,
            MusicalEvent::Cc {
                controller: 1 | 64,
                ..
            } | MusicalEvent::Cc {
                controller: OUT_CHANNEL_PRESSURE,
                ..
            }
        )),
        "nothing is left to release: {again:?}"
    );
}

#[test]
fn notes_in_turning_off_puts_a_forwarded_held_pedal_back_to_0() {
    let mut runner = keyboard_runner("keys");
    runner.layers[2].link.activate.slot = MIDI_SLOT;
    send_cc(&mut runner, 0xB2, 64, 127);

    runner.menu.set_bool_value_for_key("midi.notesIn", false);
    runner.apply_or_schedule_menu_key("midi.notesIn").unwrap();
    let released = midi_cc(&runner.messages_without_snapshot().unwrap());
    assert!(
        released.contains(&MusicalEvent::Cc {
            channel: MIDI_OUT_CHANNEL,
            controller: 64,
            value: 0,
        }),
        "{released:?}"
    );
}

#[test]
fn the_bend_belongs_to_the_slot_so_every_note_path_sounds_bent_without_resending_it() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].bend_range = 12;
    assert!(runner
        .menu
        .set_number_value_for_key("instruments.0.bend", 100));
    runner
        .apply_or_schedule_menu_key("instruments.0.bend")
        .unwrap();
    let held = audio(&runner.messages_without_snapshot().unwrap());
    assert_eq!(held, pair(0, bend_position(12.0)));

    let bends = |messages: &[RunnerMessage]| {
        audio(messages)
            .into_iter()
            .filter(|event| {
                matches!(event, MusicalEvent::Cc { controller, .. } if [BEND_MSB, BEND_LSB].contains(controller))
            })
            .count()
    };
    let notes = |messages: &[RunnerMessage]| {
        audio(messages)
            .into_iter()
            .filter(|event| matches!(event, MusicalEvent::NoteOn { channel: 0, .. }))
            .count()
    };
    let live = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert_eq!((notes(&live), bends(&live)), (1, 0), "a live press");
    let key = super::midi_note_in::send_note(&mut runner, [0x90, 64, 100]);
    assert_eq!((notes(&key), bends(&key)), (1, 0), "a Notes In key");
    assert_eq!(runner.instruments[0].bend_pct, 100);
}

#[test]
fn a_midi_slots_bend_row_ramps_as_pitch_bend_over_the_slot_glide_one_value_per_tick() {
    let mut runner = keyboard_runner("keys");
    runner.layers[2].link.activate.slot = MIDI_SLOT;
    let start = std::time::Instant::now();
    runner.instruments[MIDI_SLOT].bend_pct = 100;
    runner.queue_slot_bends();
    let first = midi_cc(&runner.messages_without_snapshot().unwrap());
    assert!(first.is_empty(), "nothing has moved yet: {first:?}");
    assert!(
        runner.next_xy_glide_deadline().is_some(),
        "the ramp asks for ticks"
    );

    let mut positions = Vec::new();
    for ms in [4, 8, 40] {
        runner
            .advance_xy_smoothing_at(start + std::time::Duration::from_millis(ms))
            .unwrap();
        let events = midi_cc(&runner.messages_without_snapshot().unwrap());
        assert_eq!(events.len(), 2, "one pitch bend per tick at {ms} ms");
        let value = |index: usize| match events[index] {
            MusicalEvent::Cc { value, .. } => u16::from(value),
            _ => unreachable!(),
        };
        positions.push(value(0) << 7 | value(1));
    }
    assert!(8192 < positions[0] && positions[0] < positions[1] && positions[1] < 16383);
    assert_eq!(positions[2], 16383);
    runner
        .advance_xy_smoothing_at(start + std::time::Duration::from_millis(80))
        .unwrap();
    assert!(midi_cc(&runner.messages_without_snapshot().unwrap()).is_empty());
    assert!(runner.next_xy_glide_deadline().is_none());
}

/// A bend row set up front: every path that sounds a note on the slot (a scan step, a Delay Stamp
/// copy, an Arp turn, a Looper replay, a live press, a Notes In key) plays it bent by the slot,
/// and none sends a bend of its own.
#[test]
fn every_note_path_plays_the_bent_slot_and_sends_no_bend_of_its_own() {
    use super::delay_stamps::scan_with_stamps;
    use super::step_landing::pulse_by_pulse;
    let bent = |runner: &mut NativeRunner| {
        runner.instruments[0].bend_range = 12;
        assert!(runner
            .menu
            .set_number_value_for_key("instruments.0.bend", 50));
        runner
            .apply_or_schedule_menu_key("instruments.0.bend")
            .unwrap();
        let held = audio(&runner.messages_without_snapshot().unwrap());
        assert_eq!(held, pair(0, bend_position(6.0)));
    };
    let counts = |messages: &[RunnerMessage]| {
        let events = audio(messages);
        let on = events
            .iter()
            .filter(|event| matches!(event, MusicalEvent::NoteOn { channel: 0, .. }))
            .count();
        let bends = events
            .iter()
            .filter(|event| matches!(event, MusicalEvent::Cc { controller, .. } if [BEND_MSB, BEND_LSB].contains(controller)))
            .count();
        (on > 0, bends)
    };

    let mut scan = super::scan_events::scan_runner("hold", &[1]);
    bent(&mut scan);
    scan.transport.transport = RuntimeTransportState::Playing;
    assert_eq!(counts(&pulse_by_pulse(&mut scan, 24)), (true, 0), "step");

    let mut stamped = scan_with_stamps(ScanLanes::Poly, 1, 0);
    bent(&mut stamped);
    assert_eq!(
        counts(&pulse_by_pulse(&mut stamped, 24)),
        (true, 0),
        "Delay copy"
    );

    let mut arp = super::arp_pool::arp_keys(ArpMode::Up, "1/16");
    bent(&mut arp);
    arp.transport.transport = RuntimeTransportState::Playing;
    for index in [1, 2] {
        super::arp_pool::press(&mut arp, index);
    }
    assert_eq!(counts(&pulse_by_pulse(&mut arp, 24)), (true, 0), "Arp turn");

    let mut looper = super::midi_note_in::playing_looper();
    bent(&mut looper);
    let note = super::midi_note_in::tile_notes()[0];
    super::midi_note_in::send_note(&mut looper, [0x90, note, 100]);
    super::midi_note_in::send_note(&mut looper, [0x80, note, 0]);
    assert_eq!(
        counts(&pulse_by_pulse(&mut looper, 96)),
        (true, 0),
        "Looper replay"
    );
}

fn bend_values(events: Vec<MusicalEvent>, channel: u8) -> Vec<u8> {
    events
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                channel: sent,
                value,
                ..
            } if sent == channel => Some(value),
            _ => None,
        })
        .collect()
}

#[test]
fn a_slot_leaving_its_destination_puts_the_bend_back_to_center_there_and_arrives_at_its_own() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].bend_range = 2;
    runner.instruments[0].midi_enabled = true;
    runner.instruments[0].midi_channel = 3;
    let sharp = bend_position(2.0 * 8191.0 / 8192.0);
    let expected = pair(0, sharp);
    assert_eq!(audio(&send_bend(&mut runner, 0, 0x7F, 0x7F)), expected);

    assert!(runner.change_instrument_type(0, InstrumentType::Midi));
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(
        audio(&messages),
        pair(0, 8192),
        "the engine slot is put back"
    );
    assert_eq!(bend_values(midi_cc(&messages), 2), vec![127, 127]);

    assert!(runner.change_instrument_type(0, InstrumentType::Synth));
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(bend_values(midi_cc(&messages), 2), vec![64, 0]);
    assert_eq!(audio(&messages), expected, "and it plays bent again");
}

#[test]
fn a_tile_on_inst_change_moves_the_keyboards_bend_to_the_new_slot_and_back() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].bend_range = 2;
    runner.instruments[1].kind = InstrumentType::Synth;
    runner.instruments[1].bend_range = 2;
    send_bend(&mut runner, 0, 0x7F, 0x7F);
    let before_change = super::link_retarget::LinkRouting::of(&runner.layers[0].link);
    runner.layers[0].link.activate.slot = 1;
    runner.apply_link_change(0, before_change);
    let messages = audio(&runner.messages_without_snapshot().unwrap());
    assert!(messages.iter().any(|event| matches!(
        event,
        MusicalEvent::Cc {
            channel: 1,
            controller: 128,
            ..
        }
    )));
    assert!(
        messages.contains(&pair(0, 8192)[0]),
        "the old instrument is put back: {messages:?}"
    );
}

#[test]
fn midi_active_turning_off_puts_the_keyboards_bend_back_to_center() {
    let mut runner = keyboard_runner("keys");
    send_bend(&mut runner, 0, 0, 0);
    assert!(runner.menu.set_bool_value_for_key("midiEnabled", false));
    runner.apply_or_schedule_menu_key("midiEnabled").unwrap();
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(audio(&messages), pair(0, 8192));
}
