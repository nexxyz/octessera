//! The voice limits a board's audio profile gives the engine: the cap bounds the lanes voices take,
//! each instrument's limit and the budget Auto Polyphony sheds voices from, and the start loads
//! set where Auto Polyphony begins to shed.

use super::*;

/// Start loads far apart from each other, so each Auto mode's own one is the one tested.
const LIMITS: VoiceLimits = VoiceLimits {
    cap: 64,
    soft_start: 0.86,
    balanced_start: 0.80,
    hard_start: 0.72,
};

fn engine_with_cap(voice_cap: usize, mode: VoiceStealingMode) -> SynthEngine {
    let mut engine = SynthEngine::with_voice_limits(
        48_000,
        VoiceLimits {
            cap: voice_cap,
            ..LIMITS
        },
    );
    engine.set_voice_stealing_mode(mode);
    engine
}

fn sounding_total(engine: &SynthEngine) -> usize {
    (0..INSTRUMENT_SLOT_COUNT)
        .map(|slot| engine.active_voice_count_for_slot(slot))
        .sum()
}

#[test]
fn each_instrument_plays_a_quarter_of_the_cap() {
    for (cap, limit) in [(64, 16), (80, 20), (96, 24), (128, 32)] {
        let engine = engine_with_cap(cap, VoiceStealingMode::AutoBalanced);
        assert_eq!(engine.voice_cap(), cap);
        assert_eq!(engine.slot_voice_limit(), limit);
    }
}

#[test]
fn a_full_instrument_steals_its_own_quietest_voice_at_its_limit() {
    let mut engine = engine_with_cap(96, VoiceStealingMode::AutoBalanced);
    for note in 0..24 {
        engine.note_on(0, 40 + note, 100, 5_000);
    }
    engine.note_on(1, 30, 100, 5_000);
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 0);

    engine.note_on(0, 90, 100, 5_000);
    engine.render_through_steal_fades();
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 1);
    assert_eq!(engine.active_voice_count_for_slot(0), 24);
    assert_eq!(engine.active_voice_count_for_slot(1), 1);
}

#[test]
fn voices_never_take_a_lane_past_the_cap() {
    let mut engine = engine_with_cap(64, VoiceStealingMode::None);
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        for note in 0..10 {
            engine.note_on(slot as u8, 40 + note, 100, 5_000);
        }
    }
    assert_eq!(sounding_total(&engine), 64);
    assert_eq!(engine.synth_voice_pool.inactive_lane_count(), 0);
    assert!(engine.profile_snapshot().cumulative_voice_admission_drops > 0);
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        assert!(engine
            .active_synth_lane_indices_for_slot(slot)
            .iter()
            .all(|lane| *lane < 64));
    }
}

#[test]
fn a_full_device_steals_across_instruments_at_the_cap() {
    let mut engine = engine_with_cap(64, VoiceStealingMode::AutoBalanced);
    for slot in 0..4 {
        for note in 0..16 {
            engine.note_on(slot, 40 + note, 100, 5_000);
        }
    }
    assert_eq!(sounding_total(&engine), 64);

    engine.note_on(4, 60, 100, 5_000);
    engine.render_through_steal_fades();
    assert_eq!(sounding_total(&engine), 64);
    assert_eq!(engine.active_voice_count_for_slot(4), 1);
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 1);
}

/// The voices left sounding when four instruments each play their whole limit at an inline
/// render load of `ratio`, or, with `worker` set, at that Capacity worker utilization.
fn sounding_under_load(
    cap: usize,
    mode: VoiceStealingMode,
    ratio: f32,
    worker: Option<f32>,
) -> usize {
    let mut engine = engine_with_cap(cap, mode);
    for _ in 0..400 {
        engine.set_runtime_load_ratio(ratio);
    }
    engine.worker_utilization_ppm = worker.map(|load| (load * 1_000_000.0) as u32);
    for slot in 0..4 {
        for note in 0..cap / 4 {
            engine.note_on(slot, 30 + note as u8, 100, 5_000);
        }
    }
    engine.render_through_steal_fades();
    sounding_total(&engine)
}

#[test]
fn polyphony_none_and_an_idle_auto_budget_allow_the_whole_cap() {
    for mode in [
        VoiceStealingMode::None,
        VoiceStealingMode::AutoSoft,
        VoiceStealingMode::AutoBalanced,
        VoiceStealingMode::AutoHard,
    ] {
        assert_eq!(sounding_under_load(80, mode, 0.0, None), 80, "{mode:?}");
    }
    assert_eq!(
        sounding_under_load(80, VoiceStealingMode::Fixed12, 0.0, None),
        12
    );
    assert_eq!(
        sounding_under_load(80, VoiceStealingMode::Fixed16, 0.0, None),
        16
    );
}

#[test]
fn auto_polyphony_starts_shedding_above_the_start_load_its_profile_set() {
    for (mode, start) in [
        (VoiceStealingMode::AutoSoft, LIMITS.soft_start),
        (VoiceStealingMode::AutoBalanced, LIMITS.balanced_start),
        (VoiceStealingMode::AutoHard, LIMITS.hard_start),
    ] {
        assert_eq!(
            sounding_under_load(64, mode, start - 0.01, None),
            64,
            "{mode:?}"
        );
        assert!(
            sounding_under_load(64, mode, start + 0.03, None) < 64,
            "{mode:?}"
        );
        assert_eq!(
            sounding_under_load(64, mode, 0.1, Some(start - 0.01)),
            64,
            "{mode:?}"
        );
        assert!(
            sounding_under_load(64, mode, 0.1, Some(start + 0.03)) < 64,
            "{mode:?}"
        );
    }
}

#[test]
fn a_full_load_takes_the_auto_budget_to_its_share_of_the_cap() {
    for (mode, minimum) in [
        (VoiceStealingMode::AutoSoft, 60),
        (VoiceStealingMode::AutoBalanced, 48),
        (VoiceStealingMode::AutoHard, 36),
    ] {
        assert_eq!(
            sounding_under_load(80, mode, 1.0, None),
            minimum,
            "{mode:?}"
        );
        assert_eq!(
            sounding_under_load(80, mode, 0.1, Some(1.0)),
            minimum,
            "{mode:?}"
        );
    }
}

#[test]
fn the_load_status_reports_the_sounding_voices_the_budget_and_the_cap() {
    let mut engine = engine_with_cap(64, VoiceStealingMode::AutoBalanced);
    for note in 0..10 {
        engine.note_on(0, 40 + note, 100, 5_000);
    }
    let idle = engine.audio_load_status();
    assert_eq!(
        (idle.sounding_voices, idle.voice_budget, idle.voice_cap),
        (10, 64, 64)
    );

    for _ in 0..400 {
        engine.set_runtime_load_ratio(1.0);
    }
    let loaded = engine.audio_load_status();
    assert_eq!((loaded.voice_budget, loaded.voice_cap), (38, 64));
}
