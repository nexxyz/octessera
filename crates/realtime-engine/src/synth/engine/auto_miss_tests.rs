//! The inline render's side of CPU Guard Auto's answer to misses and to a load the bus FX raise
//! over held notes: a cut with no note-on to carry it, in Auto only, forgotten on a CPU Guard
//! change or a new patch load and kept through edits of the same patch.

use super::glide_unison_tests::render;
use super::voice_budget::VOICE_POOL;
use super::*;
use crate::synth::{prepare_audio_config, GlideUnisonParamId};

const LIMITS: AutoStartLoads = AutoStartLoads {
    soft_start: 0.86,
    balanced_start: 0.80,
    hard_start: 0.72,
};

/// Four instruments holding eight notes each, the render settled at `load` for a second.
fn held_32(mode: VoiceStealingMode, load: f32) -> SynthEngine {
    let mut engine = SynthEngine::with_auto_start_loads(48_000, LIMITS);
    engine.set_voice_stealing_mode(mode);
    for slot in 0..4 {
        engine.set_glide_unison_param(slot, GlideUnisonParamId::MaxVoices, 8.0);
        for note in 0..8 {
            engine.note_on(slot as u8, 40 + note, 100, 60_000);
        }
    }
    settle(&mut engine, load, 1.0);
    engine
}

fn settle(engine: &mut SynthEngine, load: f32, seconds: f32) {
    for _ in 0..(seconds * 48_000.0 / 128.0) as usize {
        engine.set_runtime_load_ratio(load);
        render(engine, 1);
    }
}

fn apply_patch_load(engine: &mut SynthEngine, patch_load: u64) {
    engine.apply_prepared_audio_config(
        prepare_audio_config(
            InstrumentsConfig {
                instruments: Vec::new(),
                mixer: None,
                pan_positions: crate::synth::types::DEFAULT_PAN_POSITIONS,
                master_volume: 1.0,
            },
            None,
            None,
            48_000,
        )
        .for_patch_load(patch_load),
    );
}

fn sounding(engine: &mut SynthEngine) -> usize {
    engine.render_through_steal_fades();
    engine.audio_load_status().sounding_voices
}

#[test]
fn a_miss_under_the_start_load_cuts_the_held_voices_at_once_in_auto() {
    for mode in [
        VoiceStealingMode::AutoSoft,
        VoiceStealingMode::AutoBalanced,
        VoiceStealingMode::AutoHard,
    ] {
        let mut engine = held_32(mode, 0.5);
        assert_eq!(sounding(&mut engine), 32, "{mode:?}");
        engine.note_audio_miss();
        assert_eq!(engine.audio_load_status().voice_budget, 28, "{mode:?}");
        assert_eq!(sounding(&mut engine), 28, "{mode:?}");
        assert_eq!(engine.audio_load_status().audio_misses, 1);
    }
}

#[test]
fn fixed_and_none_count_misses_but_cut_nothing() {
    for mode in [
        VoiceStealingMode::None,
        VoiceStealingMode::Fixed32,
        VoiceStealingMode::Fixed64,
    ] {
        let mut engine = held_32(mode, 0.5);
        let before = sounding(&mut engine);
        engine.note_audio_miss();
        assert_eq!(sounding(&mut engine), before, "{mode:?}");
        assert_eq!(engine.audio_load_status().audio_misses, 1, "still counted");
    }
}

#[test]
fn a_bus_fx_load_rise_over_held_notes_cuts_without_a_note_on() {
    let mut engine = held_32(VoiceStealingMode::AutoBalanced, 0.5);
    settle(&mut engine, 0.95, 0.2);
    let left = sounding(&mut engine);
    assert!((24..32).contains(&left), "{left}");
}

#[test]
fn the_learned_start_load_is_forgotten_on_a_cpu_guard_change_and_a_new_patch_load() {
    let mut engine = held_32(VoiceStealingMode::AutoBalanced, 0.70);
    engine.note_audio_miss();
    settle(&mut engine, 0.77, 0.6);
    assert!(
        engine.audio_load_status().voice_budget < 28,
        "0.77 is over the learned 0.74"
    );

    let mut engine = held_32(VoiceStealingMode::AutoBalanced, 0.70);
    engine.note_audio_miss();
    engine.set_voice_stealing_mode(VoiceStealingMode::AutoSoft);
    engine.set_voice_stealing_mode(VoiceStealingMode::AutoBalanced);
    settle(&mut engine, 0.77, 0.6);
    assert_eq!(engine.audio_load_status().voice_budget, VOICE_POOL);

    for (patch_load, forgotten) in [(0, false), (1, true)] {
        let mut engine = held_32(VoiceStealingMode::AutoBalanced, 0.70);
        engine.note_audio_miss();
        let budget = engine.audio_load_status().voice_budget;
        apply_patch_load(&mut engine, patch_load);
        settle(&mut engine, 0.77, 0.6);
        assert_eq!(
            engine.audio_load_status().voice_budget >= budget,
            forgotten,
            "an edit of the same patch keeps 0.74, a new patch load forgets it"
        );
    }
}

#[test]
fn a_miss_after_a_cpu_guard_change_is_kept_through_an_edit_of_the_same_patch() {
    let mut engine = held_32(VoiceStealingMode::AutoBalanced, 0.70);
    apply_patch_load(&mut engine, 1);
    engine.set_voice_stealing_mode(VoiceStealingMode::AutoSoft);
    engine.set_voice_stealing_mode(VoiceStealingMode::AutoBalanced);
    engine.note_audio_miss();
    let budget = engine.audio_load_status().voice_budget;
    apply_patch_load(&mut engine, 1);
    settle(&mut engine, 0.77, 0.6);
    assert!(
        engine.audio_load_status().voice_budget < budget,
        "the edit keeps the learned 0.74, so 0.77 still cuts"
    );
}

#[test]
fn a_miss_inside_a_later_miss_hold_still_teaches_under_its_own_load() {
    let mut engine = held_32(VoiceStealingMode::AutoBalanced, 0.70);
    engine.note_audio_miss();
    settle(&mut engine, 0.72, 0.6);
    engine.note_audio_miss();
    settle(&mut engine, 0.68, 0.2);
    engine.note_audio_miss();
    let budget = engine.audio_load_status().voice_budget;
    settle(&mut engine, 0.64, 0.6);
    assert!(
        engine.audio_load_status().voice_budget < budget,
        "the third miss taught 0.62, under the second miss's 0.66"
    );
}
#[test]
fn a_cut_budget_grows_back_through_silence() {
    let mut engine = held_32(VoiceStealingMode::AutoBalanced, 0.5);
    engine.note_audio_miss();
    assert_eq!(engine.audio_load_status().voice_budget, 28);
    engine.all_notes_off();
    while !engine.is_idle() {
        render(&mut engine, 1);
    }
    for _ in 0..(20 * 48_000 / 128) {
        engine.skip_idle_block(128);
        engine.set_runtime_load_ratio(0.0);
    }
    assert_eq!(engine.audio_load_status().voice_budget, VOICE_POOL);
}

#[test]
fn a_config_from_a_new_miss_epoch_counts_its_misses_from_0() {
    let mut engine = held_32(VoiceStealingMode::AutoBalanced, 0.5);
    let count = |engine: &SynthEngine| {
        let status = engine.audio_load_status();
        (status.audio_misses, status.audio_miss_epoch)
    };
    engine.note_audio_miss();
    assert_eq!(count(&engine), (1, 0));
    apply_patch_load(&mut engine, 1);
    assert_eq!(
        count(&engine),
        (1, 0),
        "a new patch load alone keeps the epoch"
    );
    let config = |epoch| {
        prepare_audio_config(
            InstrumentsConfig {
                instruments: Vec::new(),
                mixer: None,
                pan_positions: crate::synth::types::DEFAULT_PAN_POSITIONS,
                master_volume: 1.0,
            },
            None,
            None,
            48_000,
        )
        .for_miss_epoch(epoch)
    };
    engine.apply_prepared_audio_config(config(3));
    assert_eq!(count(&engine), (0, 3));
    engine.note_audio_miss();
    engine.apply_prepared_audio_config(config(3));
    assert_eq!(
        count(&engine),
        (1, 3),
        "an edit in the same epoch keeps the count"
    );
}
