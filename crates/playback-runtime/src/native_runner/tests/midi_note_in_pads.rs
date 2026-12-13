//! A Notes In key on a Sampler or Drum plays the lowest tile stamped with its sample or voice as
//! that pad, as a finger on it would: its Tune, and with Notes In Transpose on Play Transpose
//! under the slot's Follow Transp., shifted once.

use super::midi_note_in::{keyboard_runner, send_note};
use super::*;
use crate::native_runner::state_instrument_types::NativeSampleAssignment;
use crate::protocol::TileHit;

fn tile_hits(messages: &[RunnerMessage]) -> Vec<TileHit> {
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::TileHits { hits } => hits.clone(),
            _ => Vec::new(),
        })
        .collect()
}

fn transposed_runner(offset: i8) -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transpose.offsets[0] = offset;
    runner.transpose.enabled[0] = true;
    runner.transpose.selected[0] = true;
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
        sampler.sample_assignments = vec![NativeSampleAssignment {
            x: 5,
            y: 1,
            sample_slot: 2,
            level: None,
            tune_semis: 3,
            tune_cents: 0,
        }];
        let down = tile_hits(&send_note(&mut runner, [0x90, 38, 100]));
        assert!(
            matches!(down[..], [TileHit { voice: 2, tile: 13, pitch_cents, .. }]
                if pitch_cents == cents),
            "follow {follow}: {down:?}"
        );
        let up = tile_hits(&send_note(&mut runner, [0x80, 38, 0]));
        assert!(
            matches!(
                up[..],
                [TileHit {
                    voice: 2,
                    tile: 13,
                    velocity: 0,
                    ..
                }]
            ),
            "follow {follow}: {up:?}"
        );
    }
}

#[test]
fn a_drum_key_plays_its_pad_tuned_and_transposed_once() {
    for (follow, cents) in [(true, -100 + 500), (false, -100)] {
        let mut runner = transposed_runner(5);
        runner.instruments[0].kind = InstrumentType::Drum;
        let config = Arc::make_mut(&mut runner.instruments[0].drum_config);
        config["assignments"] = json!([{ "x": 1, "y": 2, "voice": 1, "tuneSemis": -1 }]);
        config["followTranspose"] = json!(follow);
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        let gm_note = drum_config::drum_voice_midi_note(&runner.instruments[0].drum_config, 1);
        let down = tile_hits(&send_note(&mut runner, [0x90, gm_note, 100]));
        assert!(
            matches!(down[..], [TileHit { voice: 1, tile: 17, pitch_cents, .. }]
                if pitch_cents == cents),
            "follow {follow}: {down:?}"
        );
    }
}
