//! Unison copies: detune, phases, level, Plucked excitations, and that a note's copies come
//! and go together.

use super::glide_unison_tests::{engine_for, render, set, RATE};
use super::*;
use crate::synth::GlideUnisonParamId;

#[test]
fn unison_copies_sit_evenly_over_the_detune_at_distinct_phases() {
    for kind in ["synth", "fm", "pluck"] {
        let mut engine = engine_for(kind);
        set(
            &mut engine,
            &[
                (GlideUnisonParamId::UnisonVoices, 4.0),
                (GlideUnisonParamId::UnisonDetuneCents, 12.0),
            ],
        );
        engine.note_on(0, 69, 110, 2_000);
        let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
        let voices: Vec<_> = lanes
            .iter()
            .map(|lane| *engine.synth_voice_pool.lane(*lane).unwrap())
            .collect();
        assert_eq!(voices.len(), 4, "{kind}");
        let mut cents: Vec<f32> = voices
            .iter()
            .map(|voice| 1200.0 * (voice.freq_hz / 440.0).log2())
            .collect();
        cents.sort_by(f32::total_cmp);
        for (cents, expected) in cents.iter().zip([-6.0, -2.0, 2.0, 6.0]) {
            assert!((cents - expected).abs() < 1e-3, "{kind}: {cents}");
        }
        let group = voices[0].unison_group;
        assert!(group != 0 && voices.iter().all(|voice| voice.unison_group == group));
        let mut phases: Vec<f32> = voices.iter().map(|voice| voice.phase1).collect();
        phases.sort_by(f32::total_cmp);
        phases.dedup();
        assert_eq!(phases.len(), 4, "{kind}");
        assert!(render(&mut engine, 20)
            .iter()
            .all(|sample| sample.is_finite()));
    }
}

#[test]
fn a_steal_takes_a_notes_copies_together_and_leaves_no_orphan() {
    let mut engine = engine_for("synth");
    set(&mut engine, &[(GlideUnisonParamId::UnisonVoices, 4.0)]);
    for note in [60, 64, 67] {
        engine.note_on(0, note, 110, 5_000);
        render(&mut engine, 20);
    }
    let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
    let voices: Vec<_> = lanes
        .iter()
        .filter_map(|lane| engine.synth_voice_pool.lane(*lane).copied())
        .filter(|voice| voice.active)
        .collect();
    for note in [60, 64, 67] {
        let copies: Vec<_> = voices
            .iter()
            .filter(|voice| voice.midi_note == note)
            .collect();
        let fading = copies
            .iter()
            .filter(|voice| voice.declick.is_fading())
            .count();
        assert!(
            fading == 0 || fading == copies.len(),
            "note {note}: {fading} of {} copies fading",
            copies.len()
        );
    }
    let sounding: Vec<_> = voices
        .iter()
        .filter(|voice| !voice.declick.is_fading())
        .map(|voice| voice.midi_note)
        .collect();
    assert_eq!(sounding.len(), MAX_SYNTH_VOICES_PER_SLOT);
    assert_eq!(sounding.iter().filter(|note| **note == 67).count(), 4);
    assert_eq!(
        [60, 64]
            .iter()
            .filter(|note| sounding.contains(note))
            .count(),
        1,
        "{sounding:?}"
    );
}

/// The RMS of a held A4 on `kind` played as `voices` Unison copies 20 cents wide, over a second
/// after its attack.
fn held_note_rms(kind: &str, voices: f32) -> f32 {
    let mut engine = engine_for(kind);
    set(
        &mut engine,
        &[
            (GlideUnisonParamId::UnisonVoices, voices),
            (GlideUnisonParamId::UnisonDetuneCents, 20.0),
        ],
    );
    engine.note_on(0, 69, 110, 5_000);
    render(&mut engine, 40);
    let rendered = render(&mut engine, RATE as usize / 128);
    let left: Vec<f32> = rendered.iter().step_by(2).copied().collect();
    (left.iter().map(|sample| sample * sample).sum::<f32>() / left.len() as f32).sqrt()
}

#[test]
fn unison_copies_together_play_about_as_loud_as_one_note() {
    for kind in ["synth", "fm"] {
        let single = held_note_rms(kind, 1.0);
        assert!(single > 0.0, "{kind}");
        for voices in [2.0, 4.0] {
            let ratio = held_note_rms(kind, voices) / single;
            assert!((0.8..1.25).contains(&ratio), "{kind} x{voices}: {ratio}");
        }
    }
}

#[test]
fn plucked_copies_start_from_their_own_plucks() {
    let pluck = |voices: f32| {
        let mut engine = engine_for("pluck");
        set(
            &mut engine,
            &[
                (GlideUnisonParamId::UnisonVoices, voices),
                (GlideUnisonParamId::UnisonDetuneCents, 0.0),
            ],
        );
        engine.note_on(0, 69, 110, 2_000);
        let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
        let mut seeds: Vec<u32> = lanes
            .iter()
            .map(|lane| engine.synth_voice_pool.lane(*lane).unwrap().pluck.seed)
            .collect();
        seeds.sort_unstable();
        seeds.dedup();
        (seeds.len(), render(&mut engine, 40))
    };
    let (single_seeds, single) = pluck(1.0);
    let (copy_seeds, copies) = pluck(2.0);
    assert_eq!((single_seeds, copy_seeds), (1, 2));
    let coherent = std::f32::consts::SQRT_2;
    let largest_difference = single
        .iter()
        .zip(&copies)
        .map(|(one, both)| (both - one * coherent).abs())
        .fold(0.0_f32, f32::max);
    assert!(largest_difference > 1e-3, "{largest_difference}");
}

#[test]
fn with_voice_stealing_off_a_note_sounds_all_its_copies_or_none() {
    let mut engine = engine_for("synth");
    engine.set_voice_stealing_mode(VoiceStealingMode::None);
    let free = engine.synth_voice_pool.inactive_lane_count();
    for note in 0..free - 3 {
        engine.note_on(0, 20 + (note % 80) as u8, 110, 60_000);
    }
    assert_eq!(engine.synth_voice_pool.inactive_lane_count(), 3);
    set(&mut engine, &[(GlideUnisonParamId::UnisonVoices, 4.0)]);
    engine.note_on(0, 110, 110, 60_000);
    assert_eq!(engine.synth_voice_pool.inactive_lane_count(), 3);
    let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
    assert!(lanes
        .iter()
        .all(|lane| engine.synth_voice_pool.lane(*lane).unwrap().midi_note != 110));
    set(&mut engine, &[(GlideUnisonParamId::UnisonVoices, 3.0)]);
    engine.note_on(0, 110, 110, 60_000);
    assert_eq!(engine.synth_voice_pool.inactive_lane_count(), 0);
}
