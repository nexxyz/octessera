//! A Notes In key on a Sampler or Drum plays the lowest tile stamped with its sample or voice as
//! that pad, as a finger on it would: its Tune, and with Notes In Transpose on Play Transpose
//! under the slot's Follow Transp., shifted once.

use super::super::midi_drum::NativeMidiDrumPad;
use super::midi_note_in::{keyboard_runner, send_note};
use super::*;
use crate::protocol::PadHit;

fn transposed_runner(offset: i8) -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transpose.offsets[0] = offset;
    runner.transpose.enabled[0] = true;
    runner.midi.notes_in_transpose = true;
    runner
}

#[test]
fn a_sampler_key_plays_its_pad_tuned_and_transposed_once() {
    for (follow, cents) in [(true, 300 + 200), (false, 300)] {
        let mut runner = transposed_runner(2);
        let sampler = &mut runner.instruments[0];
        sampler.kind = InstrumentType::Sampler;
        sampler.sample_follow_transpose = follow;
        sampler.sample_assignments = vec![NativePadAssignment {
            pad: Pad::of_tile(5, 1),
            voice: 2,
            level: None,
            tune_semis: 3,
            tune_cents: 0,
        }];
        let down = pad_hits(&send_note(&mut runner, [0x90, 38, 100]));
        assert!(
            matches!(down[..], [PadHit { voice: 2, pad: 13, pitch_cents, .. }]
                if pitch_cents == cents),
            "follow {follow}: {down:?}"
        );
        let up = pad_releases(&send_note(&mut runner, [0x80, 38, 0]));
        assert_eq!(up, [(2, 13)], "follow {follow}");
    }
}

#[test]
fn a_drum_key_plays_its_pad_tuned_and_transposed_once() {
    for (follow, cents) in [(true, -100 + 500), (false, -100)] {
        let mut runner = transposed_runner(5);
        runner.instruments[0].kind = InstrumentType::Drum;
        assign_drum_pads(
            &mut runner.instruments[0],
            json!([{ "x": 1, "y": 2, "voice": 1, "tuneSemis": -1 }]),
        );
        Arc::make_mut(&mut runner.instruments[0].drum_pads).follow_transpose = follow;
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        let gm_note = drum_config::drum_voice_midi_note(&runner.instruments[0].drum_config, 1);
        let down = pad_hits(&send_note(&mut runner, [0x90, gm_note, 100]));
        assert!(
            matches!(down[..], [PadHit { voice: 1, pad: 17, pitch_cents, .. }]
                if pitch_cents == cents),
            "follow {follow}: {down:?}"
        );
    }
}

/// The pads a key plays are all those set to its sample slot, voice or note, and none on a slot
/// that plays notes.
#[test]
fn a_key_plays_every_pad_set_to_its_sample_voice_or_note() {
    let pads = |instrument: &NativeInstrumentSlot, note: u8| {
        let pads = midi_note_pads::pads_for_key(instrument, note).expect("an instrument with pads");
        pads.map(Pad::index).collect::<Vec<_>>()
    };
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let slot = &mut runner.instruments[0];
    let assigned = [(20, 2), (3, 2), (9, 5)];

    slot.kind = InstrumentType::Sampler;
    slot.sample_assignments = assigned
        .map(|(tile, voice)| NativePadAssignment {
            pad: Pad::of_tile(tile % GRID_WIDTH, tile / GRID_WIDTH),
            voice,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        })
        .to_vec();
    assert_eq!(pads(slot, 38), [20, 3], "sample slot 3, twice");
    assert_eq!(pads(slot, 41), [9]);
    assert!(pads(slot, 36).is_empty(), "sample slot 1 is on no pad");
    assert!(pads(slot, 35).is_empty() && pads(slot, 44).is_empty());

    slot.kind = InstrumentType::Drum;
    let tiles =
        assigned.map(|(tile, voice)| json!({ "x": tile % 8, "y": tile / 8, "voice": voice }));
    assign_drum_pads(slot, json!(tiles));
    let note = |voice| drum_config::drum_voice_midi_note(&slot.drum_config, voice);
    let (twice, once, unplaced) = (note(2), note(5), note(0));
    assert_eq!(pads(slot, twice), [20, 3]);
    assert_eq!(pads(slot, once), [9]);
    assert!(pads(slot, unplaced).is_empty());

    slot.kind = InstrumentType::MidiDrum;
    slot.midi_drum.assignments = [(20, 38), (3, 38), (9, 41)]
        .map(|(tile, note)| NativeMidiDrumPad {
            pad: Pad::of_tile(tile % GRID_WIDTH, tile / GRID_WIDTH),
            note,
            velocity: 100,
        })
        .to_vec();
    assert_eq!(pads(slot, 38), [20, 3]);
    assert_eq!(pads(slot, 41), [9]);
    assert!(pads(slot, 40).is_empty());

    for kind in [
        InstrumentType::Synth,
        InstrumentType::Midi,
        InstrumentType::None,
    ] {
        slot.kind = kind;
        assert!((0..=127).all(|note| midi_note_pads::pads_for_key(slot, note).is_none()));
    }
}

/// With two pads of one drum the key presses the lower, and in Stamp mode, where a tile with no
/// note stamped plays nothing, the lower one that plays; with neither stamped the key is silent.
#[test]
fn a_drum_key_presses_the_lowest_of_its_pads_that_plays() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Drum;
    assign_drum_pads(
        &mut runner.instruments[0],
        json!([{ "x": 1, "y": 2, "voice": 1 }, { "x": 5, "y": 4, "voice": 1 }]),
    );
    let key = drum_config::drum_voice_midi_note(&runner.instruments[0].drum_config, 1);
    let pads = |runner: &mut NativeRunner| {
        let hits = pad_hits(&send_note(runner, [0x90, key, 100]));
        send_note(runner, [0x80, key, 0]);
        hits.into_iter().map(|hit| hit.pad).collect::<Vec<_>>()
    };
    assert_eq!(pads(&mut runner), [17]);
    runner.layers[0].link.note_stamps.mode = crate::native_runner::note_stamps::NoteMode::Stamp;
    runner.refresh_all_layer_links();
    assert!(pads(&mut runner).is_empty());
    runner.layers[0].link.note_stamps.tiles[37] = Some(60);
    runner.refresh_all_layer_links();
    assert_eq!(pads(&mut runner), [37]);
}
