//! Pads in the Arp: every pad down is a turn, by note and then by pad, whatever it has on it. An
//! empty pad's turn is silent, and each turn plays the sample its pad has by then.

use super::*;

/// The pads `TILES` play, in their order.
const PADS: [u8; 4] = [9, 18, 28, 46];

/// Slot 0 a `kind` whose pads have the `(tile of TILES, voice)` of `assigned`, on `arp_keys` at a
/// turn every 1/16.
fn pad_keys(kind: InstrumentType, assigned: &[(usize, usize)], mode: ArpMode) -> NativeRunner {
    let mut runner = arp_keys(mode, "1/16");
    let instrument = &mut runner.instruments[0];
    instrument.kind = kind;
    let assignments = assigned
        .iter()
        .map(|(index, voice)| NativePadAssignment {
            pad: Pad::of_tile(TILES[index - 1].0, TILES[index - 1].1),
            voice: *voice,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        })
        .collect();
    if kind == InstrumentType::Drum {
        std::sync::Arc::make_mut(&mut instrument.drum_pads).assignments = assignments;
    } else {
        instrument.sample_assignments = assignments;
    }
    runner
}

/// When each hit of the next `pulses` pulses falls, in pulses, with its voice.
fn hits(runner: &mut NativeRunner, pulses: u32) -> Vec<(u32, u8)> {
    (1..=pulses)
        .flat_map(|pulse| {
            let messages = internal_pulses(runner, 1);
            let hits = pad_hits(&messages);
            hits.into_iter()
                .map(move |hit| (pulse, hit.voice))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn voices(hits: &[(u32, u8)]) -> Vec<u8> {
    hits.iter().map(|(_, voice)| *voice).collect()
}

/// Pads go round from the lowest note up, in whatever order they have their sounds.
#[test]
fn pads_go_round_by_note() {
    for kind in [InstrumentType::Drum, InstrumentType::Sampler] {
        let mut runner = pad_keys(kind, &[(1, 3), (2, 1), (3, 2)], ArpMode::Up);
        for index in [3, 1, 2] {
            press(&mut runner, index);
        }
        assert_eq!(voices(&hits(&mut runner, 36)), [3, 1, 2, 3, 1], "{kind:?}");
    }
}

/// Pads of one note go round in pad order, and two pads with one sample are two turns.
#[test]
fn pads_of_one_note_go_round_by_pad() {
    let mut runner = pad_keys(InstrumentType::Sampler, &[], ArpMode::Up);
    runner.instruments[0].sample_assignments = [(1, 4), (3, 4), (5, 7)]
        .map(|(x, voice)| NativePadAssignment {
            pad: Pad::of_tile(x, 2),
            voice,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        })
        .into();
    for x in [5, 3, 1] {
        device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": 2 }));
    }
    assert_eq!(voices(&hits(&mut runner, 48)), [4, 4, 7, 4, 4, 7, 4]);
}

/// Tiles of one note are a turn each on a synth too: three tiles on one note and one above it play
/// the low note three times a pass.
#[test]
fn every_tile_of_one_note_has_its_own_turn() {
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    for (x, y) in [(1, 1), (3, 1), (6, 1), (2, 2)] {
        device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": y }));
    }
    let [low, high, ..] = row_notes();
    assert_eq!(notes(&turns(&mut runner, 36)), [low, low, low, high, low]);
}

/// A pad with nothing on it takes its turn in silence, so the others keep their places.
#[test]
fn an_empty_pads_turn_is_silent() {
    for kind in [InstrumentType::Drum, InstrumentType::Sampler] {
        let mut runner = pad_keys(kind, &[(1, 3), (3, 2)], ArpMode::Up);
        for index in [1, 2, 3] {
            press(&mut runner, index);
        }
        let played = hits(&mut runner, 47);
        assert_eq!(voices(&played), [3, 2, 3, 2], "{kind:?}");
        let gaps = played.windows(2).map(|pair| pair[1].0 - pair[0].0);
        assert_eq!(gaps.collect::<Vec<_>>(), [12, 6, 12], "{kind:?}");
    }
}

/// A pad that gets another sample while its tile is down plays it from its next turn on, and the
/// key's release ends the sample that rings then.
#[test]
fn a_reassigned_pad_plays_its_new_sample_from_the_next_turn() {
    let mut runner = pad_keys(InstrumentType::Sampler, &[(2, 1)], ArpMode::Up);
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    press(&mut runner, 2);
    assert_eq!(voices(&hits(&mut runner, 14)), [1]);
    let (x, y) = TILES[1];
    runner.handle_sample_assignment_grid_press(0, 5, x, y);
    let cut = runner.messages_without_snapshot().unwrap();
    assert_eq!(pad_releases(&cut), [(1, PADS[1])]);
    assert_eq!(voices(&hits(&mut runner, 12)), [5, 5]);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": x, "y": y }),
    );
    let ended = pulse_by_pulse(&mut runner, 12);
    assert_eq!(pad_releases(&ended).last(), Some(&(5, PADS[1])));
    assert_eq!(runner.held_keys.held_count(), 0);
}
