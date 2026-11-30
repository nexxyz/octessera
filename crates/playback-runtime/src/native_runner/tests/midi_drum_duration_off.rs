//! MIDI Drum Duration at Off: a Link hit, its Arp turns and its Retrig copies send only their
//! note-ons, a Notes In key still ends at its key-up, and the row skips from 10 ms to Off.

use super::midi_note_in::{keyboard_runner, midi, send_note, MIDI_SLOT};
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumTile;
use platform_core::TileTriggerKind;

fn duration_key() -> String {
    format!("instruments.{MIDI_SLOT}.midiDrum.durationMs")
}

/// Layer 1 plays a MIDI Drum on channel 10, its tile 2, 3 stamped with a snare, on its events and
/// its Live Inst.
fn midi_drum_runner() -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    let drum = &mut runner.instruments[MIDI_SLOT];
    drum.kind = InstrumentType::MidiDrum;
    drum.midi_drum.settings.enabled = true;
    drum.midi_drum.settings.channel = 10;
    drum.midi_drum.assignments = vec![NativeMidiDrumTile {
        x: 2,
        y: 3,
        note: 38,
        velocity: 90,
    }];
    let link = &mut runner.layers[0].link;
    link.activate_slot = MIDI_SLOT;
    link.deactivate_slot = MIDI_SLOT;
    link.live_slot = MIDI_SLOT;
    runner.menu.rebuild(runner.menu_config());
    runner.refresh_active_mapping_config();
    runner
}

fn duration(runner: &NativeRunner) -> u16 {
    runner.instruments[MIDI_SLOT].midi_drum.settings.duration_ms
}

/// One fine detent of the Duration row, as Main turns it while Fn is held.
fn turn_duration(runner: &mut NativeRunner, delta: i8) {
    let key = duration_key();
    assert!(runner.menu.turn_key_with_precision(&key, delta, false));
    runner.apply_menu_key_edit(&key).unwrap();
}

#[test]
fn duration_turns_from_ten_ms_down_to_off_and_from_off_up_to_ten_ms() {
    let mut runner = midi_drum_runner();
    let key = duration_key();
    assert!(runner.menu.set_number_value_for_key(&key, 10));
    runner.apply_menu_key_edit(&key).unwrap();
    assert_eq!(duration(&runner), 10);

    turn_duration(&mut runner, -1);
    assert_eq!(duration(&runner), 0);
    assert_eq!(runner.menu.number_for_key(&key), Some(0));
    assert_eq!(
        crate::native_menu::format_values::format_display_value(Some(&key), 0),
        "Off"
    );

    turn_duration(&mut runner, 1);
    assert_eq!(duration(&runner), 10);
    assert_eq!(runner.menu.number_for_key(&key), Some(10));
}

#[test]
fn with_duration_off_a_link_hit_its_arp_turns_and_its_retrig_copies_send_no_note_off() {
    for (mode, retrigger_count) in [(ArpMode::Up, 0), (ArpMode::None, 2)] {
        with_duration_off_sends_no_note_off(mode, retrigger_count);
    }
}

fn with_duration_off_sends_no_note_off(mode: ArpMode, retrigger_count: u8) {
    let mut runner = midi_drum_runner();
    runner.instruments[MIDI_SLOT].midi_drum.settings.duration_ms = 0;
    runner.layers[0].link.arp.mode = mode;
    runner.layers[0].link.activate_timing.retrigger_count = retrigger_count;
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
fn with_duration_off_a_notes_in_key_still_ends_at_its_key_up() {
    let mut runner = midi_drum_runner();
    runner.instruments[MIDI_SLOT].midi_drum.settings.duration_ms = 0;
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

/// A patch loads with Duration at Off (0) or 10 to 2000 ms, and with nothing in between.
#[test]
fn a_patch_loads_duration_off_or_ten_to_two_thousand_ms_only() {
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
        payload["runtimeConfig"]["instruments"][MIDI_SLOT]["midiDrum"]["durationMs"] = json!(saved);
        let result = runner.apply_config_payload(payload);
        assert_eq!(result.is_ok(), loads, "{saved}: {result:?}");
        if loads {
            assert_eq!(u64::from(duration(&runner)), saved);
        }
    }
}
