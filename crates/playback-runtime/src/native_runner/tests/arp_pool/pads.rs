//! Pads in the Arp: every pad down is a turn, by note and then by pad, whatever it has on it. An
//! empty pad's turn is silent, and each turn plays the sample its pad has by then. Octaves and
//! Custom steps reach pads as they do any note: a pad that follows the pitch moves by them, any
//! other plays as it is, and a pad's copies that come out as one sound at one time are heard once.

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
/// key's release ends the sample that rings then, or on a Hold Sampler leaves it to its Gate.
#[test]
fn a_reassigned_pad_plays_its_new_sample_from_the_next_turn() {
    for note_behavior in [NoteBehavior::Hold, NoteBehavior::Oneshot] {
        let mut runner = pad_keys(InstrumentType::Sampler, &[(2, 1)], ArpMode::Up);
        runner.instruments[0].note_behavior = note_behavior;
        runner.instruments[0].note_off_cuts = true;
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
        let cut = (note_behavior == NoteBehavior::Oneshot).then_some((5, PADS[1]));
        assert_eq!(pad_releases(&ended).last().copied(), cut);
        assert_eq!(runner.held_keys.held_count(), 0);
    }
}

fn follow_pitch(runner: &mut NativeRunner, on: bool) {
    let instrument = &mut runner.instruments[0];
    instrument.sample_follow_pitch = on;
    std::sync::Arc::make_mut(&mut instrument.drum_pads).follow_pitch = on;
}

/// When each hit of the next `pulses` pulses falls, in pulses, with how many semitones above the
/// first of them it plays.
fn heights(runner: &mut NativeRunner, pulses: u32) -> Vec<(u32, i16)> {
    let mut heard = Vec::new();
    for pulse in 1..=pulses {
        let hits = pad_hits(&internal_pulses(runner, 1));
        heard.extend(hits.into_iter().map(|hit| (pulse, hit.pitch_cents / 100)));
    }
    let first = heard[0].1;
    (heard.into_iter())
        .map(|(pulse, pitch)| (pulse, pitch - first))
        .collect()
}

/// Octaves gives a pad its copies, each a turn: under Follow Pitch they climb, else the pad comes
/// round again as it is.
#[test]
fn octaves_reach_pads() {
    for kind in [InstrumentType::Drum, InstrumentType::Sampler] {
        for (follows, expected) in [(true, [0, 12, 24, 0]), (false, [0, 0, 0, 0])] {
            let mut runner = pad_keys(kind, &[(1, 3)], ArpMode::Up);
            runner.layers[0].link.arp.octave_spread = 2;
            follow_pitch(&mut runner, follows);
            press(&mut runner, 1);
            let played = heights(&mut runner, 30);
            assert_eq!(
                played,
                [12, 18, 24, 30]
                    .into_iter()
                    .zip(expected)
                    .collect::<Vec<_>>(),
                "{kind:?} follows {follows}"
            );
        }
    }
}

/// A pad's own copies that come out as one sound in one turn, as its octaves without Follow Pitch,
/// are heard once, not louder; two pads with one sample both sound.
#[test]
fn copies_of_one_pads_sound_in_one_turn_are_heard_once() {
    for kind in [InstrumentType::Drum, InstrumentType::Sampler] {
        for mode in [ArpMode::Direct, ArpMode::ChordStrike, ArpMode::Strum] {
            for (follows, copies) in [(true, 3), (false, 1)] {
                let mut runner = pad_keys(kind, &[(1, 3)], mode);
                runner.layers[0].link.arp.octave_spread = 2;
                follow_pitch(&mut runner, follows);
                press(&mut runner, 1);
                let first = (heights(&mut runner, 17).iter())
                    .filter(|(pulse, _)| *pulse == 12)
                    .count();
                assert_eq!(first, copies, "{kind:?} {mode:?} follows {follows}");
            }
        }
        let mut runner = pad_keys(kind, &[(1, 3), (2, 3)], ArpMode::ChordStrike);
        press(&mut runner, 1);
        press(&mut runner, 2);
        let both = [(12, 3), (12, 3), (18, 3), (18, 3)];
        assert_eq!(hits(&mut runner, 18), both, "{kind:?}");
    }
}

/// A copy that would rise above the top note is left out, on a pad as on a synth.
#[test]
fn a_copy_above_the_top_note_is_left_out_on_a_pad_too() {
    let top = |runner: &mut NativeRunner| {
        let link = &mut runner.layers[0].link;
        link.arp.octave_spread = 3;
        link.note_stamps.mode = NoteMode::Stamp;
        let (x, y) = TILES[0];
        link.note_stamps.tiles[y * GRID_WIDTH + x] = Some(110);
        runner.refresh_all_layer_links();
        press(runner, 1);
    };
    let mut synth = arp_keys(ArpMode::Up, "1/16");
    top(&mut synth);
    assert_eq!(notes(&turns(&mut synth, 30)), [110, 122, 110, 122]);
    let mut sampler = pad_keys(InstrumentType::Sampler, &[(1, 3)], ArpMode::Up);
    // Down from the highest pitch a pad plays.
    sampler.instruments[0].sample_assignments[0].tune_semis = -24;
    follow_pitch(&mut sampler, true);
    top(&mut sampler);
    let played = heights(&mut sampler, 30);
    assert_eq!(played, [(12, 0), (18, 12), (24, 0), (30, 12)]);
}

/// Custom's steps move a pad that follows the pitch, and any other plays each step as it is.
#[test]
fn custom_steps_reach_pads() {
    use crate::native_runner::link_arp_pattern::PatternStep;
    use crate::native_runner::StepVariant::{Note, Octave};
    for (follows, expected) in [(true, [0, 12, 0, 12]), (false, [0, 0, 0, 0])] {
        let mut runner = pad_keys(InstrumentType::Sampler, &[(1, 3)], ArpMode::Custom);
        let pattern = &mut runner.layers[0].link.arp.pattern;
        pattern.steps = Default::default();
        for (step, variant) in [Note, Octave].into_iter().enumerate() {
            pattern.steps[step] = Some(PatternStep { degree: 1, variant });
        }
        pattern.length = 2;
        follow_pitch(&mut runner, follows);
        press(&mut runner, 1);
        let played = heights(&mut runner, 30);
        let played = played.into_iter().map(|(_, height)| height);
        assert_eq!(played.collect::<Vec<_>>(), expected, "follows {follows}");
    }
}

/// A One-Shot pad plays its sound out, however short the Arp Gate makes its turns.
#[test]
fn the_arp_gate_never_cuts_a_one_shot_pad() {
    for kind in [InstrumentType::Drum, InstrumentType::Sampler] {
        let mut runner = pad_keys(kind, &[(1, 3)], ArpMode::Up);
        runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
        runner.instruments[0].note_off_cuts = true;
        runner.layers[0].link.arp.gate_pct = 10;
        press(&mut runner, 1);
        let played = pulse_by_pulse(&mut runner, 30);
        let lengths = pad_hits(&played)
            .iter()
            .map(|hit| hit.length_ms)
            .collect::<Vec<_>>();
        assert_eq!(lengths, [None; 4], "{kind:?}");
        assert!(pad_releases(&played).is_empty(), "{kind:?}");
    }
}

/// A Hold Sampler lets each turn go after the Arp's Gate, the length a synth's turn has, and the
/// last one plays its Gate out as its key goes up.
#[test]
fn a_hold_sampler_plays_the_arp_gate() {
    let turns = |kind| {
        let mut runner = pad_keys(kind, &[(1, 3)], ArpMode::Up);
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        runner.layers[0].link.arp.gate_pct = 40;
        press(&mut runner, 1);
        let mut played = pulse_by_pulse(&mut runner, 30);
        let (x, y) = TILES[0];
        let up = json!({ "type": "grid_release", "x": x, "y": y });
        played.extend(device_input(&mut runner, up));
        assert!(pad_releases(&played).is_empty(), "{kind:?}");
        played
    };
    let sampler = pad_hits(&turns(InstrumentType::Sampler))
        .iter()
        .map(|hit| hit.length_ms)
        .collect::<Vec<_>>();
    let synth = turns(InstrumentType::Synth)
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => events.clone(),
            _ => vec![],
        })
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { duration_ms, .. } => Some(duration_ms),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        sampler.len() >= 2 && sampler.iter().all(Option::is_some),
        "{sampler:?}"
    );
    assert_eq!(sampler, synth);
}

/// A held press and an Arp turn of one key at one instant sound as the louder one, whole, whichever
/// comes first, on a Hold Sampler with its note on two pads as on a Synth.
#[test]
fn a_held_press_and_a_turn_of_its_key_at_once_sound_as_the_louder() {
    use crate::native_runner::held_keys::{KeyEvent, KeyPress};
    for kind in [InstrumentType::Synth, InstrumentType::Sampler] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.instruments[0].kind = kind;
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        for x in [2, 4] {
            runner.handle_sample_assignment_grid_press(0, 2, x, 3);
        }
        let press = |x, velocity, length_ms| {
            let (key, _) = crate::native_runner::tests::arp_fixtures::synth_key(0, 60);
            let key = KeyPress {
                pad: Some(Pad::of_tile(x, 3)),
                velocity,
                length_ms,
                holds: false,
                ..key
            };
            KeyEvent::Press(key, None)
        };
        for (held, turn) in [(60, 100), (100, 60)] {
            let louder = if held > turn { None } else { Some(50) };
            let (first, next) = (press(2, held, None), press(4, turn, Some(50)));
            for keys in [vec![first.clone(), next.clone()], vec![next, first]] {
                let mut events = RoutedMusicalEvents {
                    keys,
                    ..RoutedMusicalEvents::default()
                };
                runner.land_keys(&mut events.keys);
                crate::native_runner::tick_keys::dedupe_note_ons(&mut events, &runner.instruments);
                let lengths = events.keys.iter().map(|event| match event {
                    KeyEvent::Press(press, _) => press.length_ms,
                    other => panic!("{other:?}"),
                });
                assert_eq!(
                    lengths.collect::<Vec<_>>(),
                    [louder],
                    "{kind:?} held {held}"
                );
            }
        }
    }
}
