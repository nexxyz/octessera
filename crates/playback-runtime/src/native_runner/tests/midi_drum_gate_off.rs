//! MIDI Drum Gate at Off: a Link hit, its Arp turns and its Retrig copies send only their
//! note-ons, a Notes In key still ends at its key-up, and the row skips from 10 ms to Off. In
//! Note mode a hit holds its Gate Note at the tempo it starts at, as a One-Shot Gate does.

use super::midi_note_in::{keyboard_runner, midi, send_note, MIDI_SLOT};
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumPad;
use platform_core::TileTriggerKind;

fn gate_key() -> String {
    format!("instruments.{MIDI_SLOT}.midiDrum.gateMs")
}

/// Layer 1 plays a MIDI Drum on channel 10, its tile 2, 3 stamped with a snare, on its events and
/// its Live Inst.
fn midi_drum_runner() -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    let drum = &mut runner.instruments[MIDI_SLOT];
    drum.kind = InstrumentType::MidiDrum;
    drum.midi_drum.settings.enabled = true;
    drum.midi_drum.settings.channel = 10;
    drum.midi_drum.assignments = vec![NativeMidiDrumPad {
        pad: Pad::of_tile(2, 3),
        note: 38,
        velocity: 90,
    }];
    let link = &mut runner.layers[0].link;
    link.activate.slot = MIDI_SLOT;
    link.deactivate.slot = MIDI_SLOT;
    link.live_slot = MIDI_SLOT;
    runner.rebuild_menu();
    runner.refresh_all_layer_links();
    runner
}

fn gate(runner: &NativeRunner) -> u16 {
    runner.instruments[MIDI_SLOT].midi_drum.settings.gate.ms
}

/// One fine detent of the Gate row, as Main turns it while Fn is held.
fn turn_gate(runner: &mut NativeRunner, delta: i8) {
    let key = gate_key();
    assert!(runner.menu.turn_key_with_precision(&key, delta, false));
    runner.apply_menu_key_edit(&key).unwrap();
}

#[test]
fn gate_turns_from_ten_ms_down_to_off_and_from_off_up_to_ten_ms() {
    let mut runner = midi_drum_runner();
    let key = gate_key();
    assert!(runner.menu.set_number_value_for_key(&key, 10));
    runner.apply_menu_key_edit(&key).unwrap();
    assert_eq!(gate(&runner), 10);

    turn_gate(&mut runner, -1);
    assert_eq!(gate(&runner), 0);
    assert_eq!(runner.menu.number_for_key(&key), Some(0));
    assert_eq!(
        crate::native_menu::format_values::format_display_value(Some(&key), 0),
        "Off"
    );

    turn_gate(&mut runner, 1);
    assert_eq!(gate(&runner), 10);
    assert_eq!(runner.menu.number_for_key(&key), Some(10));
}

#[test]
fn with_gate_off_a_link_hit_its_arp_turns_and_its_retrig_copies_send_no_note_off() {
    for (mode, retrigger_count) in [(ArpMode::Up, 0), (ArpMode::None, 2)] {
        with_gate_off_sends_no_note_off(mode, retrigger_count);
    }
}

fn with_gate_off_sends_no_note_off(mode: ArpMode, retrigger_count: u8) {
    let mut runner = midi_drum_runner();
    runner.instruments[MIDI_SLOT].midi_drum.settings.gate.ms = 0;
    runner.layers[0].link.arp.mode = mode;
    runner.layers[0].link.stamp_every_tile("0", retrigger_count);
    let mut events = midi(&layer_event(
        &mut runner,
        0,
        (2, 3),
        TileTriggerKind::Activate,
    ));
    for _ in 0..4 {
        let pulses = runner.step_pulses_for_layer(0);
        events.extend(midi(&internal_pulses(&mut runner, pulses)));
    }
    assert!(events.len() > 1, "{events:?}");
    assert!(
        events.iter().all(|event| matches!(
            event,
            MusicalEvent::NoteOn {
                channel: 9,
                note: 38,
                duration_ms: None,
                ..
            }
        )),
        "{events:?}"
    );
}

#[test]
fn with_gate_off_a_notes_in_key_still_ends_at_its_key_up() {
    let mut runner = midi_drum_runner();
    runner.instruments[MIDI_SLOT].midi_drum.settings.gate.ms = 0;
    let down = midi(&send_note(&mut runner, [0x90, 38, 90]));
    let up = midi(&send_note(&mut runner, [0x80, 38, 0]));
    assert!(
        matches!(
            down[..],
            [MusicalEvent::NoteOn {
                channel: 9,
                note: 38,
                duration_ms: None,
                ..
            }]
        ),
        "{down:?}"
    );
    assert_eq!(
        up,
        [MusicalEvent::NoteOff {
            channel: 9,
            note: 38
        }]
    );
}

/// A patch loads with Gate at Off (0) or 10 to 2000 ms, and with nothing in between.
#[test]
fn a_patch_loads_gate_off_or_ten_to_two_thousand_ms_only() {
    for (saved, loads) in [
        (0, true),
        (5, false),
        (9, false),
        (10, true),
        (2000, true),
        (2001, false),
    ] {
        let mut runner = midi_drum_runner();
        let mut payload = runner.config_payload();
        payload["runtimeConfig"]["instruments"][MIDI_SLOT]["midiDrum"]["gateMs"] = json!(saved);
        let result = runner.apply_config_payload(payload);
        assert_eq!(result.is_ok(), loads, "{saved}: {result:?}");
        if loads {
            assert_eq!(u64::from(gate(&runner)), saved);
        }
    }
}

#[test]
fn a_note_mode_gate_follows_the_tempo_each_hit_starts_at() {
    let mut runner = midi_drum_runner();
    let prefix = format!("instruments.{MIDI_SLOT}.midiDrum");
    for (key, value) in [("gateMode", "note"), ("gateNote", "1/8")] {
        let key = format!("{prefix}.{key}");
        assert!(runner.menu.set_enum_value_for_key(&key, value), "{key}");
        runner.apply_or_schedule_menu_key(&key).unwrap();
    }
    assert!(runner.menu.item_for_key(&gate_key()).is_none());
    let mut lengths = Vec::new();
    for bpm in [120.0, 60.0] {
        runner.transport.bpm = bpm;
        let events = midi(&layer_event(
            &mut runner,
            0,
            (2, 3),
            TileTriggerKind::Activate,
        ));
        lengths.extend(events.iter().filter_map(|event| match event {
            MusicalEvent::NoteOn {
                note: 38,
                duration_ms,
                ..
            } => Some(*duration_ms),
            _ => None,
        }));
    }
    assert_eq!(lengths, [Some(250), Some(500)]);
}
