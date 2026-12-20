//! The two layers of voice limits: each instrument's Max Voices, then the device budget
//! Polyphony keeps (Auto by load, a fixed 32 or 64, or None up to the pool), with the 256-lane pool
//! as the last limit.

use super::glide_unison_tests::{engine_for, render, set};
use super::voice_budget::VOICE_POOL;
use super::*;
use crate::synth::GlideUnisonParamId;

/// Start loads far apart from each other, so each Auto mode's own one is the one tested.
const LIMITS: AutoStartLoads = AutoStartLoads {
    soft_start: 0.86,
    balanced_start: 0.80,
    hard_start: 0.72,
};

fn engine_in(mode: VoiceStealingMode) -> SynthEngine {
    let mut engine = SynthEngine::with_auto_start_loads(48_000, LIMITS);
    engine.set_voice_stealing_mode(mode);
    engine
}

fn set_max_voices(engine: &mut SynthEngine, slot: usize, voices: f32) {
    assert_eq!(
        engine.set_glide_unison_param(slot, GlideUnisonParamId::MaxVoices, voices),
        crate::synth::ScalarMutation::Changed
    );
}

fn sounding_total(engine: &SynthEngine) -> usize {
    (0..INSTRUMENT_SLOT_COUNT)
        .map(|slot| engine.active_voice_count_for_slot(slot))
        .sum()
}

/// A Sampler plays its first sample on note 36; the other types play `note`.
fn pitch(kind: &str, note: u8) -> u8 {
    if kind == "sampler" {
        36
    } else {
        note
    }
}

/// Slot 0's voices in the pool its type plays from.
fn slot_voices(engine: &SynthEngine, kind: &str) -> usize {
    if kind == "sampler" {
        engine.active_sample_voice_count_for_slot(0)
    } else {
        engine.active_voice_count_for_slot(0)
    }
}

fn play(engine: &mut SynthEngine, slot: u8, notes: usize) {
    for note in 0..notes {
        engine.note_on(slot, 30 + note as u8, 100, 5_000);
    }
}

#[test]
fn each_instrument_plays_eight_voices_until_its_max_voices_changes() {
    let mut engine = engine_in(VoiceStealingMode::AutoBalanced);
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        assert_eq!(engine.slot_voice_limit(slot), 8);
    }
    play(&mut engine, 0, 12);
    engine.render_through_steal_fades();
    assert_eq!(engine.active_voice_count_for_slot(0), 8);

    set_max_voices(&mut engine, 1, 64.0);
    play(&mut engine, 1, 70);
    engine.render_through_steal_fades();
    assert_eq!(engine.active_voice_count_for_slot(1), 64);
    assert_eq!(
        engine.set_glide_unison_param(1, GlideUnisonParamId::MaxVoices, 300.0),
        crate::synth::ScalarMutation::Unchanged
    );
    set_max_voices(&mut engine, 2, 0.0);
    assert_eq!(engine.slot_voice_limit(2), 1);
}

#[test]
fn a_full_instrument_steals_its_own_quietest_voice() {
    let mut engine = engine_in(VoiceStealingMode::AutoBalanced);
    set_max_voices(&mut engine, 0, 24.0);
    play(&mut engine, 0, 24);
    engine.note_on(1, 30, 100, 5_000);
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 0);

    engine.note_on(0, 90, 100, 5_000);
    engine.render_through_steal_fades();
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 1);
    assert_eq!(engine.active_voice_count_for_slot(0), 24);
    assert_eq!(engine.active_voice_count_for_slot(1), 1);
}

#[test]
fn one_max_voice_plays_mono_each_note_taking_over_from_the_last() {
    for kind in ["synth", "sampler"] {
        let mut engine = engine_for(kind);
        set(&mut engine, &[(GlideUnisonParamId::MaxVoices, 1.0)]);
        for note in [60, 64, 67] {
            engine.note_on(0, pitch(kind, note), 100, 5_000);
            render(&mut engine, 20);
            assert_eq!(slot_voices(&engine, kind), 1, "{kind}");
        }
        assert_eq!(
            engine.profile_snapshot().cumulative_voice_steals,
            2,
            "{kind}"
        );
    }
}

#[test]
fn unison_copies_count_against_max_voices_and_go_together() {
    let mut engine = engine_for("synth");
    set(
        &mut engine,
        &[
            (GlideUnisonParamId::UnisonVoices, 4.0),
            (GlideUnisonParamId::MaxVoices, 8.0),
        ],
    );
    for note in [40, 44, 48] {
        engine.note_on(0, note, 100, 5_000);
        render(&mut engine, 20);
    }
    assert_eq!(engine.active_voice_count_for_slot(0), 8);
    let sounding: Vec<u8> = engine
        .synth_voice_pool
        .slot_lanes(0)
        .unwrap()
        .iter()
        .filter_map(|lane| engine.synth_voice_pool.lane(*lane))
        .filter(|voice| voice.active)
        .map(|voice| voice.midi_note)
        .collect();
    assert!(!sounding.contains(&40));
    assert_eq!(sounding.iter().filter(|note| **note == 44).count(), 4);
    assert_eq!(sounding.iter().filter(|note| **note == 48).count(), 4);
}

#[test]
fn lowering_max_voices_fades_the_quietest_voices_past_it_at_once() {
    for kind in ["synth", "sampler"] {
        let mut engine = engine_for(kind);
        set(&mut engine, &[(GlideUnisonParamId::MaxVoices, 16.0)]);
        for note in 0..12 {
            engine.note_on(0, pitch(kind, 40 + note), 60 + note * 4, 5_000);
            render(&mut engine, 4);
        }
        assert_eq!(slot_voices(&engine, kind), 12, "{kind}");
        set(&mut engine, &[(GlideUnisonParamId::MaxVoices, 4.0)]);
        render(&mut engine, 20);
        assert_eq!(slot_voices(&engine, kind), 4, "{kind}");
        assert_eq!(
            engine.profile_snapshot().cumulative_voice_steals,
            8,
            "{kind}"
        );
    }
}

#[test]
fn polyphony_none_ignores_the_load_and_plays_up_to_max_voices_and_the_pool() {
    let mut engine = engine_in(VoiceStealingMode::None);
    for _ in 0..400 {
        engine.set_runtime_load_ratio(2.0);
    }
    play(&mut engine, 0, 12);
    engine.render_through_steal_fades();
    assert_eq!(engine.active_voice_count_for_slot(0), 8);

    for slot in 0..INSTRUMENT_SLOT_COUNT {
        if slot != 0 {
            set_max_voices(&mut engine, slot, 64.0);
        }
    }
    set_max_voices(&mut engine, 0, 64.0);
    for slot in 0..INSTRUMENT_SLOT_COUNT as u8 {
        play(&mut engine, slot, 40);
    }
    assert_eq!(sounding_total(&engine), VOICE_POOL);
    assert_eq!(engine.synth_voice_pool.inactive_lane_count(), 0);
    assert!(engine.profile_snapshot().cumulative_voice_admission_drops > 0);
    assert_eq!(engine.audio_load_status().voice_budget, VOICE_POOL);
}

#[test]
fn a_full_pool_steals_across_instruments_outside_none() {
    let mut engine = engine_in(VoiceStealingMode::AutoBalanced);
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        set_max_voices(&mut engine, slot, 64.0);
    }
    for slot in 0..4 {
        play(&mut engine, slot, 64);
    }
    assert_eq!(sounding_total(&engine), VOICE_POOL);

    engine.note_on(4, 60, 100, 5_000);
    engine.render_through_steal_fades();
    assert_eq!(sounding_total(&engine), VOICE_POOL);
    assert_eq!(engine.active_voice_count_for_slot(4), 1);
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 1);
}

#[test]
fn fixed_polyphony_keeps_32_or_64_at_any_load() {
    for (mode, budget) in [
        (VoiceStealingMode::Fixed32, 32),
        (VoiceStealingMode::Fixed64, 64),
    ] {
        for load in [0.0, 2.0] {
            let mut engine = engine_in(mode);
            for _ in 0..400 {
                engine.set_runtime_load_ratio(load);
            }
            for slot in 0..4 {
                set_max_voices(&mut engine, slot.into(), 24.0);
                play(&mut engine, slot, 24);
            }
            engine.render_through_steal_fades();
            assert_eq!(sounding_total(&engine), budget, "{mode:?} at {load}");
        }
    }
}

/// The voices left sounding when four instruments play eight voices each and the load then
/// reads `load` for a second, on the inline render or, with `worker`, the routing-tree workers.
fn sounding_after_load(mode: VoiceStealingMode, load: f32, worker: bool) -> usize {
    let mut engine = engine_in(mode);
    for slot in 0..4 {
        play(&mut engine, slot, 8);
    }
    let (ratio, utilization) = if worker {
        (0.1, Some(load))
    } else {
        (load, None)
    };
    engine.worker_utilization_ppm = utilization.map(|load| (load * 1_000_000.0) as u32);
    for _ in 0..400 {
        engine.set_runtime_load_ratio(ratio);
        render(&mut engine, 1);
    }
    engine.render_through_steal_fades();
    sounding_total(&engine)
}

#[test]
fn auto_sheds_above_the_start_load_its_profile_set_and_not_below_it() {
    for (mode, start) in [
        (VoiceStealingMode::AutoSoft, LIMITS.soft_start),
        (VoiceStealingMode::AutoBalanced, LIMITS.balanced_start),
        (VoiceStealingMode::AutoHard, LIMITS.hard_start),
    ] {
        for worker in [false, true] {
            assert_eq!(
                sounding_after_load(mode, start - 0.01, worker),
                32,
                "{mode:?}"
            );
            let shed = sounding_after_load(mode, start + 0.1, worker);
            assert!((8..32).contains(&shed), "{mode:?} worker {worker}: {shed}");
        }
    }
}

#[test]
fn a_full_block_sheds_in_proportion_and_a_wild_load_stops_at_the_floor() {
    let shed = sounding_after_load(VoiceStealingMode::AutoBalanced, 1.0, false);
    assert!(shed <= (32.0 * LIMITS.balanced_start) as usize, "{shed}");
    assert_eq!(
        sounding_after_load(VoiceStealingMode::AutoHard, 2.0, false),
        super::auto_voice_budget::AUTO_VOICE_FLOOR
    );
}

#[test]
fn the_load_status_reports_the_sounding_voices_and_the_budget() {
    let mut engine = engine_in(VoiceStealingMode::AutoBalanced);
    play(&mut engine, 0, 8);
    play(&mut engine, 1, 2);
    let idle = engine.audio_load_status();
    assert_eq!((idle.sounding_voices, idle.voice_budget), (10, VOICE_POOL));

    engine.set_runtime_load_ratio(2.0);
    engine.set_runtime_load_ratio(2.0);
    engine.set_runtime_load_ratio(2.0);
    engine.set_runtime_load_ratio(2.0);
    engine.set_runtime_load_ratio(2.0);
    let loaded = engine.audio_load_status();
    assert!(loaded.voice_budget < 10, "{}", loaded.voice_budget);
    assert_eq!(loaded.sounding_voices, loaded.voice_budget.max(8));
}

#[test]
fn a_polyphony_change_starts_auto_from_the_whole_pool() {
    let mut engine = engine_in(VoiceStealingMode::AutoBalanced);
    play(&mut engine, 0, 8);
    for _ in 0..40 {
        engine.set_runtime_load_ratio(2.0);
    }
    assert!(engine.global_voice_budget() < VOICE_POOL);
    engine.set_voice_stealing_mode(VoiceStealingMode::AutoSoft);
    assert_eq!(engine.global_voice_budget(), VOICE_POOL);
}

#[test]
fn a_burst_far_over_the_start_load_is_cut_in_proportion_in_its_second_block() {
    let mut engine = engine_in(VoiceStealingMode::AutoBalanced);
    for slot in 0..4 {
        play(&mut engine, slot, 8);
    }
    for _ in 0..100 {
        engine.set_runtime_load_ratio(0.3);
    }
    engine.set_runtime_load_ratio(2.0);
    assert_eq!(
        engine.global_voice_budget(),
        VOICE_POOL,
        "one slow block cuts nothing"
    );
    engine.set_runtime_load_ratio(0.3);
    engine.set_runtime_load_ratio(2.0);
    engine.set_runtime_load_ratio(2.0);
    let expected = (32.0 * LIMITS.balanced_start / 2.0).floor() as usize;
    assert_eq!(engine.global_voice_budget(), expected);
    engine.render_through_steal_fades();
    assert_eq!(sounding_total(&engine), expected);
}

#[test]
fn switching_to_a_fixed_budget_fades_the_excess_at_once() {
    let mut engine = engine_in(VoiceStealingMode::AutoBalanced);
    for slot in 0..8 {
        play(&mut engine, slot, 8);
    }
    engine.set_voice_stealing_mode(VoiceStealingMode::Fixed32);
    engine.render_through_steal_fades();
    assert_eq!(sounding_total(&engine), 32);
}
