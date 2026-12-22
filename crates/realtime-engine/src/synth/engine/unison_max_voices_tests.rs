//! A note's Unison copies always fit its slot's Max Voices: below the copy count the slot plays
//! one whole note at a time, each new note taking over from the last.

use super::glide_unison_tests::{engine_for, render, set};
use super::*;
use crate::synth::GlideUnisonParamId;

/// The notes slot 0 sounds, one entry per voice, once every steal fade has finished.
fn sounding_notes(engine: &mut SynthEngine) -> Vec<u8> {
    render(engine, 20);
    let mut notes: Vec<u8> = engine
        .synth_voice_pool
        .slot_lanes(0)
        .unwrap()
        .iter()
        .filter_map(|lane| engine.synth_voice_pool.lane(*lane))
        .filter(|voice| voice.active)
        .map(|voice| voice.midi_note)
        .collect();
    notes.sort_unstable();
    notes
}

fn unison(voices: f32) -> (GlideUnisonParamId, f32) {
    (GlideUnisonParamId::UnisonVoices, voices)
}

fn max_voices(voices: f32) -> (GlideUnisonParamId, f32) {
    (GlideUnisonParamId::MaxVoices, voices)
}

#[test]
fn max_voices_below_the_copies_plays_one_whole_note_at_a_time() {
    for (copies, limit) in [(4, 1), (4, 2), (2, 1)] {
        let mut engine = engine_for("synth");
        set(
            &mut engine,
            &[unison(copies as f32), max_voices(limit as f32)],
        );
        for note in [60, 64, 67] {
            engine.note_on(0, note, 100, 5_000);
            assert_eq!(
                sounding_notes(&mut engine),
                vec![note; copies],
                "Unison {copies}, Max Voices {limit}"
            );
        }
        assert_eq!(
            engine.profile_snapshot().cumulative_voice_steals,
            2,
            "Unison {copies}, Max Voices {limit}"
        );
    }
}

#[test]
fn lowering_max_voices_below_the_copies_keeps_the_newest_whole_note() {
    let mut engine = engine_for("synth");
    set(&mut engine, &[unison(4.0), max_voices(8.0)]);
    engine.note_on(0, 60, 100, 5_000);
    render(&mut engine, 4);
    engine.note_on(0, 64, 100, 5_000);
    assert_eq!(sounding_notes(&mut engine).len(), 8);

    set(&mut engine, &[max_voices(1.0)]);
    assert_eq!(sounding_notes(&mut engine), vec![64; 4]);
}

#[test]
fn a_held_note_keeps_its_copies_when_unison_changes_under_it() {
    let mut engine = engine_for("synth");
    set(&mut engine, &[unison(4.0), max_voices(1.0)]);
    engine.note_on(0, 60, 100, 5_000);
    set(&mut engine, &[unison(2.0), max_voices(2.0)]);
    assert_eq!(sounding_notes(&mut engine), vec![60; 4]);

    engine.note_on(0, 64, 100, 5_000);
    assert_eq!(sounding_notes(&mut engine), vec![64; 2]);

    set(&mut engine, &[unison(1.0), max_voices(1.0)]);
    engine.note_on(0, 67, 100, 5_000);
    assert_eq!(sounding_notes(&mut engine), vec![67]);

    set(&mut engine, &[unison(4.0)]);
    engine.note_on(0, 69, 100, 5_000);
    assert_eq!(sounding_notes(&mut engine), vec![69; 4]);
}

#[test]
fn lowering_max_voices_with_mixed_unison_trims_to_the_limit_at_once() {
    let mut engine = engine_for("synth");
    set(&mut engine, &[unison(4.0), max_voices(8.0)]);
    engine.note_on(0, 48, 1, 5_000);
    set(&mut engine, &[unison(1.0)]);
    for note in [60, 62, 64, 65] {
        engine.note_on(0, note, 127, 5_000);
    }
    render(&mut engine, 20);
    assert_eq!(sounding_notes(&mut engine).len(), 8);

    set(&mut engine, &[max_voices(2.0)]);
    let left = sounding_notes(&mut engine);
    assert!(
        !left.contains(&48),
        "the quietest note, the Unison one, goes first"
    );
    assert_eq!(left.len(), 2, "{left:?}");
}
