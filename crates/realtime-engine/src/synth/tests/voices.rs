use super::*;
use crate::synth::{
    prepare_instrument_slot_config, MomentaryFxTarget, VoiceStealingMode,
    MAX_SAMPLE_VOICES_PER_SLOT, MAX_SYNTH_VOICES_PER_SLOT, SYNTH_VOICE_LANE_CAPACITY,
};
use serde_json::json;
use std::collections::BTreeMap;

mod cc_latch;
mod note_off_transitions;
mod polyphony;
mod pool_stress;
mod profile_snapshot;
mod sample_release;

#[test]
fn synth_voice_cap_limits_per_slot_to_configured_cap() {
    let mut engine = SynthEngine::new(48_000);
    for i in 0..MAX_SYNTH_VOICES_PER_SLOT {
        engine.note_on(0, (60 + i) as u8, 100, 2_000);
    }

    assert_eq!(
        engine.active_voice_count_for_slot(0),
        MAX_SYNTH_VOICES_PER_SLOT
    );
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 0);
}

#[test]
fn logical_slots_share_the_central_synth_voice_pool() {
    let mut engine = SynthEngine::new(48_000);
    engine.note_on(0, 60, 100, 2_000);
    engine.note_on(1, 72, 100, 2_000);

    assert_eq!(engine.active_synth_lane_indices_for_slot(0), vec![0]);
    assert_eq!(engine.active_synth_lane_indices_for_slot(1), vec![1]);
    assert_eq!(engine.profile_snapshot().active_synth_voices, 2);
}

#[test]
fn inactive_synth_lane_is_reusable_across_logical_slots() {
    let mut engine = SynthEngine::new(48_000);
    engine.note_on(0, 60, 100, 0);
    for _ in 0..20_000 {
        let _ = engine.next_sample();
    }
    assert_eq!(engine.active_voice_count_for_slot(0), 0);

    engine.note_on(1, 72, 100, 2_000);
    assert_eq!(engine.active_synth_lane_indices_for_slot(1), vec![0]);
}

#[test]
fn per_slot_synth_cap_is_admission_policy_not_pool_partition() {
    let mut engine = SynthEngine::new(48_000);
    for note in 0..MAX_SYNTH_VOICES_PER_SLOT {
        engine.note_on(0, (60 + note) as u8, 100, 2_000);
    }
    engine.note_on(1, 72, 100, 2_000);

    assert_eq!(
        engine.active_voice_count_for_slot(0),
        MAX_SYNTH_VOICES_PER_SLOT
    );
    assert_eq!(engine.active_voice_count_for_slot(1), 1);
    assert_eq!(
        engine.active_synth_lane_indices_for_slot(1),
        vec![MAX_SYNTH_VOICES_PER_SLOT]
    );
    assert_eq!(
        engine.profile_snapshot().active_synth_voices,
        MAX_SYNTH_VOICES_PER_SLOT + 1
    );
}

#[test]
fn voice_steal_is_scoped_to_instrument_slot() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_voice_stealing_mode(VoiceStealingMode::Fixed16);
    for i in 0..MAX_SYNTH_VOICES_PER_SLOT {
        engine.note_on(0, (60 + i) as u8, 100, 2_000);
        engine.note_on(1, (72 + i) as u8, 100, 2_000);
    }
    engine.note_on(0, 90, 100, 2_000);
    engine.render_through_steal_fades();

    assert_eq!(
        engine.active_voice_count_for_slot(0),
        MAX_SYNTH_VOICES_PER_SLOT
    );
    assert_eq!(
        engine.active_voice_count_for_slot(1),
        MAX_SYNTH_VOICES_PER_SLOT
    );
}

#[test]
fn all_notes_off_clears_synth_sample_and_preview_voices() {
    let mut engine = SynthEngine::new(48_000);
    engine.apply_prepared_instrument_owner(
        1,
        prepare_instrument_slot_config(InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "sampler".into(),
            synth: default_synth_config(),
            mixer: None,
            vibrato: Default::default(),
            voicing: Default::default(),
        }),
        None,
    );
    engine.set_sample_banks(vec![sample_bank(vec![1.0; 16_384]); INSTRUMENT_SLOT_COUNT]);
    engine.note_on(0, 60, 100, 50_000);
    engine.note_on(1, 36, 100, 50_000);
    engine.preview_sample(SampleBuffer {
        samples: vec![0.25; 256].into_boxed_slice().into(),
        channels: 1,
        sample_rate: 48_000,
    });

    assert_eq!(engine.profile_snapshot().active_synth_voices, 1);
    assert_eq!(engine.profile_snapshot().active_sample_voices, 1);
    assert_eq!(engine.profile_snapshot().active_preview_sample_voices, 1);

    engine.all_notes_off();
    for _ in 0..20_000 {
        let _ = engine.next_sample();
    }

    let snapshot = engine.profile_snapshot();
    assert_eq!(snapshot.active_synth_voices, 0);
    assert_eq!(snapshot.active_sample_voices, 0);
    assert_eq!(snapshot.active_preview_sample_voices, 0);
}

#[test]
fn cc_updates_mod_slots_without_all_notes_off_semantics() {
    let mut engine = SynthEngine::new(48_000);
    engine.cc(0, 74, 127);
    engine.cc(0, 71, 64);
    let (cutoff, resonance) = engine.mod_values_for_slot(0);
    assert!(cutoff.is_some_and(|cutoff| cutoff > 0.99));
    assert!(resonance.is_some_and(|resonance| resonance > 0.49 && resonance < 0.51));

    engine.note_on(0, 60, 100, 50_000);
    engine.cc(0, 74, 0);
    assert_eq!(engine.active_voice_count_for_slot(0), 1);
}

#[test]
fn note_on_rejects_a_slot_past_the_last_and_keeps_a_zero_velocity_note() {
    let mut engine = SynthEngine::new(48_000);
    engine.note_on(200, 60, 0, 1_000);
    assert_eq!(
        engine.active_voice_count_for_slot(INSTRUMENT_SLOT_COUNT - 1),
        0
    );
    engine.note_on(INSTRUMENT_SLOT_COUNT as u8 - 1, 60, 0, 1_000);
    assert_eq!(
        engine.active_voice_count_for_slot(INSTRUMENT_SLOT_COUNT - 1),
        1
    );
    for _ in 0..100 {
        let s = engine.next_sample();
        assert!(s.is_finite());
    }
}

#[test]
fn zero_duration_note_releases_after_minimum_samples() {
    let mut engine = SynthEngine::new(48_000);
    engine.note_on(0, 60, 100, 0);
    for _ in 0..20_000 {
        let _ = engine.next_sample();
    }
    assert_eq!(engine.active_voice_count_for_slot(0), 0);
}

#[test]
fn long_running_event_stream_stays_finite() {
    let mut engine = SynthEngine::new(48_000);
    for i in 0..200 {
        let slot = (i % INSTRUMENT_SLOT_COUNT) as u8;
        let note = 36 + (i % 48) as u8;
        let vel = 1 + (i % 127) as u8;
        engine.note_on(slot, note, vel, 50 + (i % 200) as u32);
        engine.cc(slot, 74, (i % 128) as u8);
        engine.cc(slot, 71, ((i * 3) % 128) as u8);
        if i % 11 == 0 {
            engine.cc(slot, 74, 0);
        }
        for _ in 0..128 {
            let s = engine.next_sample();
            assert!(s.is_finite());
            assert!((-1.0..=1.0).contains(&s));
        }
    }
}

#[test]
fn auto_hard_global_voice_budget_reduces_polyphony_under_load() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_voice_stealing_mode(VoiceStealingMode::AutoHard);
    for _ in 0..20 {
        engine.set_runtime_load_ratio(2.0);
    }

    for slot in 0..INSTRUMENT_SLOT_COUNT {
        for note in 0..MAX_SYNTH_VOICES_PER_SLOT {
            engine.note_on(slot as u8, 36 + note as u8, 100, 5_000);
        }
    }
    engine.render_through_steal_fades();

    let active: usize = (0..INSTRUMENT_SLOT_COUNT)
        .map(|slot| engine.active_voice_count_for_slot(slot))
        .sum();
    let status = engine.audio_load_status();

    assert!(active <= (SYNTH_VOICE_LANE_CAPACITY as f32 * 0.45).round() as usize);
    assert!(active > 16);
    assert!(engine.profile_snapshot().cumulative_voice_steals > 0);
    assert!(status.ratio > 1.0);
}

#[test]
fn audio_load_status_has_no_worker_warning_without_persistent_evidence() {
    let engine = SynthEngine::new(48_000);
    let status = engine.audio_load_status();

    assert_eq!(status.worker_utilization, None);
    assert!(!status.missed_quantum_flash);
}

#[cfg(feature = "routing-tree-executor")]
#[test]
fn audio_load_status_reports_native_worker_warning_fields() {
    let mut engine = SynthEngine::new(48_000);
    engine.observe_worker_utilization(900_000);
    let status = engine.audio_load_status();

    assert_eq!(status.worker_utilization, Some(0.9));
    assert!(!status.missed_quantum_flash);
}

#[test]
fn disabled_global_voice_budget_preserves_per_slot_cap() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_voice_stealing_mode(VoiceStealingMode::None);
    for _ in 0..20 {
        engine.set_runtime_load_ratio(2.0);
    }

    for slot in 0..INSTRUMENT_SLOT_COUNT {
        for note in 0..MAX_SYNTH_VOICES_PER_SLOT {
            engine.note_on(slot as u8, 48 + note as u8, 100, 5_000);
        }
    }

    let active: usize = (0..INSTRUMENT_SLOT_COUNT)
        .map(|slot| engine.active_voice_count_for_slot(slot))
        .sum();

    assert_eq!(active, INSTRUMENT_SLOT_COUNT * MAX_SYNTH_VOICES_PER_SLOT);
    assert_eq!(
        engine.profile_snapshot().active_synth_voices,
        INSTRUMENT_SLOT_COUNT * MAX_SYNTH_VOICES_PER_SLOT
    );
}

#[test]
fn omitted_slots_preserve_voices_but_type_edits_retire_old_synth_voices() {
    let mut engine = SynthEngine::new(48_000);
    engine.note_on(0, 60, 100, 5_000);
    engine.set_instruments(InstrumentsConfig {
        instruments: Vec::new(),
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    assert_eq!(engine.active_voice_count_for_slot(0), 1);

    engine.apply_prepared_instrument_owner(
        0,
        prepare_instrument_slot_config(InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "sampler".into(),
            synth: default_synth_config(),
            mixer: None,
            vibrato: Default::default(),
            voicing: Default::default(),
        }),
        None,
    );
    assert_eq!(engine.active_voice_count_for_slot(0), 0);
}

#[test]
fn fair_global_voice_stealing_balances_two_hot_slots() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_voice_stealing_mode(VoiceStealingMode::Fixed12);
    for _ in 0..20 {
        engine.set_runtime_load_ratio(2.0);
    }

    for note in 0..8 {
        engine.note_on(0, (60 + note) as u8, 100, 5_000);
        engine.note_on(1, (72 + note) as u8, 100, 5_000);
    }
    engine.render_through_steal_fades();

    assert_eq!(engine.active_voice_count_for_slot(0), 6);
    assert_eq!(engine.active_voice_count_for_slot(1), 6);
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 4);
}

#[test]
fn overload_across_many_slots_preserves_one_voice_per_slot() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_voice_stealing_mode(VoiceStealingMode::Fixed12);
    for _ in 0..20 {
        engine.set_runtime_load_ratio(2.0);
    }

    for slot in 0..8 {
        for note in 0..2 {
            engine.note_on(slot as u8, (48 + note) as u8, 100, 5_000);
        }
    }
    engine.render_through_steal_fades();

    let active_per_slot: Vec<_> = (0..8)
        .map(|slot| engine.active_voice_count_for_slot(slot))
        .collect();
    assert!(active_per_slot.iter().all(|count| *count >= 1));
    assert_eq!(active_per_slot.iter().sum::<usize>(), 12);
}

#[test]
fn sample_voice_cap_limits_per_slot_to_configured_cap() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "sampler".into(),
            synth: default_synth_config(),
            mixer: Some(InstrumentMixerConfig {
                route: MixerRoute::Direct,
                pan_pos: 0,
                volume: 100.0,
            }),
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    engine.set_sample_banks(vec![sample_bank(vec![1.0; 16_384]); INSTRUMENT_SLOT_COUNT]);

    for _ in 0..(MAX_SAMPLE_VOICES_PER_SLOT + 1) {
        engine.note_on(0, 36, 100, 2_000);
    }
    engine.render_through_steal_fades();

    assert_eq!(
        engine.profile_snapshot().active_sample_voices,
        MAX_SAMPLE_VOICES_PER_SLOT
    );
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 1);
}

#[test]
fn logical_sample_slots_share_the_central_sample_voice_pool() {
    let mut engine = multi_slot_sample_voice_engine();
    engine.note_on(0, 36, 100, 2_000);
    engine.note_on(1, 36, 100, 2_000);

    assert_eq!(engine.active_sample_lane_indices_for_slot(0), vec![0]);
    assert_eq!(engine.active_sample_lane_indices_for_slot(1), vec![1]);
    assert_eq!(engine.profile_snapshot().active_sample_voices, 2);
}

#[test]
fn inactive_sample_lane_is_reusable_across_logical_slots() {
    let mut engine = multi_slot_sample_voice_engine();
    engine.note_on(0, 36, 100, 2_000);
    for _ in 0..20_000 {
        let _ = engine.next_sample();
    }
    assert_eq!(engine.active_sample_voice_count_for_slot(0), 0);

    engine.note_on(1, 36, 100, 2_000);
    assert_eq!(engine.active_sample_lane_indices_for_slot(1), vec![0]);
}

#[test]
fn sample_bank_replacement_and_note_off_clear_central_lanes() {
    let mut engine = multi_slot_sample_voice_engine();
    engine.note_on(0, 36, 100, 2_000);
    engine.note_off(0, 36);
    assert_eq!(engine.active_sample_voice_count_for_slot(0), 1);
    for _ in 0..1_000 {
        engine.next_stereo_sample();
    }
    assert_eq!(engine.active_sample_voice_count_for_slot(0), 0);

    engine.note_on(0, 36, 100, 2_000);
    let _retired = engine.apply_prepared_sample_bank(0, sample_bank(vec![0.5; 32]));
    assert_eq!(engine.active_sample_voice_count_for_slot(0), 0);
    assert!(engine.active_sample_lane_indices_for_slot(0).is_empty());

    engine.note_on(1, 36, 100, 2_000);
    engine.set_sample_banks(vec![sample_bank(vec![0.25; 32])]);
    assert_eq!(engine.profile_snapshot().active_sample_voices, 0);
}

#[test]
fn sample_voice_none_global_budget_reaches_central_capacity() {
    let mut engine = multi_slot_sample_voice_engine();
    engine.set_voice_stealing_mode(VoiceStealingMode::None);
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        for _ in 0..MAX_SAMPLE_VOICES_PER_SLOT {
            engine.note_on(slot as u8, 36, 100, 2_000);
        }
    }
    assert_eq!(
        engine.profile_snapshot().active_sample_voices,
        INSTRUMENT_SLOT_COUNT * MAX_SAMPLE_VOICES_PER_SLOT
    );
}

#[test]
fn sample_routing_and_type_edits_retire_old_voices_with_prepared_parity() {
    let mut canonical = multi_slot_sample_voice_engine();
    let mut prepared = multi_slot_sample_voice_engine();
    canonical.note_on(0, 36, 100, 2_000);
    prepared.note_on(0, 36, 100, 2_000);

    let next = InstrumentSlotConfig {
        fm: None,
        pluck: None,
        drum: None,
        kind: "synth".into(),
        synth: default_synth_config(),
        mixer: Some(InstrumentMixerConfig {
            route: MixerRoute::Direct,
            pan_pos: DEFAULT_PAN_POSITIONS / 2,
            volume: 100.0,
        }),
        vibrato: Default::default(),
        voicing: Default::default(),
    };
    canonical.apply_prepared_instrument_owner(
        0,
        prepare_instrument_slot_config(next.clone()),
        None,
    );
    prepared.apply_prepared_instrument_owner(0, prepare_instrument_slot_config(next), None);

    assert_eq!(
        canonical.profile_snapshot().active_sample_voices,
        prepared.profile_snapshot().active_sample_voices
    );
    assert!(canonical.active_sample_lane_indices_for_slot(0).is_empty());
    assert!(prepared.active_sample_lane_indices_for_slot(0).is_empty());
}

fn multi_slot_sample_voice_engine() -> SynthEngine {
    let mut engine = SynthEngine::new(48_000);
    engine.set_instruments(InstrumentsConfig {
        instruments: (0..INSTRUMENT_SLOT_COUNT)
            .map(|_| InstrumentSlotConfig {
                fm: None,
                pluck: None,
                drum: None,
                kind: "sampler".into(),
                synth: default_synth_config(),
                mixer: None,
                vibrato: Default::default(),
                voicing: Default::default(),
            })
            .collect(),
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    engine.set_sample_banks(vec![sample_bank(vec![1.0; 16_384]); INSTRUMENT_SLOT_COUNT]);
    engine
}
