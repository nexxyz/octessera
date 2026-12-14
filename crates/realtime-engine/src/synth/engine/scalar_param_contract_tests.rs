use super::super::scalar_param::{SampleBankParamId, SampleSlotField, ScalarMutation, SynthParamId};

#[test]
fn synth_scalar_ids_match_exact_dotted_paths() {
    let expected = [
        (SynthParamId::Osc1LevelPct, "synth.osc1.levelPct"),
        (SynthParamId::Osc1DetuneCents, "synth.osc1.detuneCents"),
        (SynthParamId::Osc1PulseWidthPct, "synth.osc1.pulseWidthPct"),
        (SynthParamId::Osc2LevelPct, "synth.osc2.levelPct"),
        (SynthParamId::Osc2DetuneCents, "synth.osc2.detuneCents"),
        (SynthParamId::Osc2PulseWidthPct, "synth.osc2.pulseWidthPct"),
        (SynthParamId::AmpGainPct, "synth.amp.gainPct"),
        (
            SynthParamId::AmpVelocitySensitivityPct,
            "synth.amp.velocitySensitivityPct",
        ),
        (SynthParamId::AmpEnvAttackMs, "synth.ampEnv.attackMs"),
        (SynthParamId::AmpEnvDecayMs, "synth.ampEnv.decayMs"),
        (SynthParamId::AmpEnvSustainPct, "synth.ampEnv.sustainPct"),
        (SynthParamId::AmpEnvReleaseMs, "synth.ampEnv.releaseMs"),
        (SynthParamId::FilterCutoffHz, "synth.filter.cutoffHz"),
        (SynthParamId::FilterResonance, "synth.filter.resonance"),
        (
            SynthParamId::FilterEnvAmountPct,
            "synth.filter.envAmountPct",
        ),
        (
            SynthParamId::FilterKeyTrackingPct,
            "synth.filter.keyTrackingPct",
        ),
        (SynthParamId::FilterEnvAttackMs, "synth.filterEnv.attackMs"),
        (SynthParamId::FilterEnvDecayMs, "synth.filterEnv.decayMs"),
        (
            SynthParamId::FilterEnvSustainPct,
            "synth.filterEnv.sustainPct",
        ),
        (
            SynthParamId::FilterEnvReleaseMs,
            "synth.filterEnv.releaseMs",
        ),
    ];
    assert_eq!(expected.len(), SynthParamId::ALL.len());
    for ((id, path), expected_id) in expected.into_iter().zip(SynthParamId::ALL) {
        assert_eq!(id, expected_id);
        assert_eq!(serde_json::to_string(&id).unwrap(), format!("\"{path}\""));
        assert_eq!(SynthParamId::from_path(path), Some(id));
    }
}

#[test]
fn sample_scalar_ids_match_exact_dotted_paths() {
    use SampleBankParamId::*;
    let starts = [
        Slot1StartPct, Slot2StartPct, Slot3StartPct, Slot4StartPct, Slot5StartPct, Slot6StartPct,
        Slot7StartPct, Slot8StartPct,
    ];
    let loops = [
        Slot1Loop, Slot2Loop, Slot3Loop, Slot4Loop, Slot5Loop, Slot6Loop, Slot7Loop, Slot8Loop,
    ];
    let slot_paths = (0..8)
        .map(|slot| (starts[slot], format!("sample.slots.{slot}.startPct")))
        .chain((0..8).map(|slot| (loops[slot], format!("sample.slots.{slot}.loop"))))
        .chain(
            ["loopStartPct", "loopEndPct", "loopFadeMs"]
                .into_iter()
                .flat_map(|name| (0..8).map(move |slot| (name, slot)))
                .zip(&SampleBankParamId::ALL[21..45])
                .map(|((name, slot), id)| (*id, format!("sample.slots.{slot}.{name}"))),
        );
    let expected = [
        (SampleBankParamId::TuneSemis, "sample.tuneSemis"),
        (SampleBankParamId::AmpGainPct, "sample.amp.gainPct"),
        (
            SampleBankParamId::AmpVelocitySensitivityPct,
            "sample.amp.velocitySensitivityPct",
        ),
        (SampleBankParamId::FilterCutoffHz, "sample.filter.cutoffHz"),
        (
            SampleBankParamId::FilterResonance,
            "sample.filter.resonance",
        ),
    ]
    .map(|(id, path)| (id, path.to_string()))
    .into_iter()
    .chain(slot_paths)
    .chain(
        [
            (FilterEnvAmountPct, "sample.filter.envAmountPct"),
            (FilterKeyTrackingPct, "sample.filter.keyTrackingPct"),
            (AmpEnvAttackMs, "sample.ampEnv.attackMs"),
            (AmpEnvDecayMs, "sample.ampEnv.decayMs"),
            (AmpEnvSustainPct, "sample.ampEnv.sustainPct"),
            (AmpEnvReleaseMs, "sample.ampEnv.releaseMs"),
            (FilterEnvAttackMs, "sample.filterEnv.attackMs"),
            (FilterEnvDecayMs, "sample.filterEnv.decayMs"),
            (FilterEnvSustainPct, "sample.filterEnv.sustainPct"),
            (FilterEnvReleaseMs, "sample.filterEnv.releaseMs"),
        ]
        .map(|(id, path)| (id, path.to_string())),
    )
    .collect::<Vec<_>>();
    assert_eq!(expected.len(), SampleBankParamId::ALL.len());
    for ((id, path), expected_id) in expected.into_iter().zip(SampleBankParamId::ALL) {
        assert_eq!(id, expected_id);
        assert_eq!(serde_json::to_string(&id).unwrap(), format!("\"{path}\""));
        assert_eq!(SampleBankParamId::from_path(&path), Some(id));
    }
    assert_eq!(Slot3Loop.sample_slot(), Some((2, SampleSlotField::LoopMode)));
    assert_eq!(
        Slot8StartPct.sample_slot(),
        Some((7, SampleSlotField::StartPct))
    );
    assert_eq!(
        Slot2LoopEndPct.sample_slot(),
        Some((1, SampleSlotField::LoopEndPct))
    );
    assert_eq!(TuneSemis.sample_slot(), None);
    assert_eq!(FilterEnvAmountPct.sample_slot(), None);
    assert_eq!(
        Slot8LoopFadeMs.sample_slot(),
        Some((7, SampleSlotField::LoopFadeMs))
    );
}

#[test]
fn typed_scalar_updates_preserve_all_existing_clamps() {
    let mut engine = SynthEngine::new(48_000);
    let synth_updates = [
        (SynthParamId::AmpGainPct, 120.0),
        (SynthParamId::AmpVelocitySensitivityPct, -1.0),
        (SynthParamId::AmpEnvAttackMs, -1.0),
        (SynthParamId::AmpEnvDecayMs, 6_000.0),
        (SynthParamId::AmpEnvSustainPct, 120.0),
        (SynthParamId::AmpEnvReleaseMs, 20_000.0),
        (SynthParamId::FilterCutoffHz, 0.0),
        (SynthParamId::FilterResonance, 300.0),
        (SynthParamId::FilterEnvAmountPct, -200.0),
        (SynthParamId::FilterKeyTrackingPct, 120.0),
        (SynthParamId::FilterEnvAttackMs, -1.0),
        (SynthParamId::FilterEnvDecayMs, 6_000.0),
        (SynthParamId::FilterEnvSustainPct, 120.0),
        (SynthParamId::FilterEnvReleaseMs, 20_000.0),
    ];
    for (id, value) in synth_updates {
        assert_eq!(
            engine.set_synth_param_typed(0, id, value),
            ScalarMutation::Changed
        );
    }
    for (id, value) in [
        (SynthParamId::Osc1LevelPct, 200.0),
        (SynthParamId::Osc2LevelPct, -1.0),
        (SynthParamId::Osc1DetuneCents, -500.0),
        (SynthParamId::Osc2DetuneCents, 500.0),
        (SynthParamId::Osc1PulseWidthPct, -1.0),
        (SynthParamId::Osc2PulseWidthPct, 500.0),
    ] {
        assert_eq!(
            engine.set_synth_param_typed(0, id, value),
            ScalarMutation::Changed
        );
    }
    engine.land_live_param_glides();
    let synth = engine.instruments[0];
    assert_eq!((synth.osc1.level_pct, synth.osc2.level_pct), (100.0, 0.0));
    assert_eq!(
        (synth.osc1.detune_cents, synth.osc2.detune_cents),
        (-50.0, 50.0)
    );
    assert_eq!(
        (synth.osc1.pulse_width_pct, synth.osc2.pulse_width_pct),
        (5.0, 95.0)
    );
    assert_eq!(
        synth_scalar_values(&engine, 0),
        [
            100.0, 0.0, 0.0, 5_000.0, 100.0, 10_000.0, 20.0, 255.0, -100.0, 100.0, 0.0, 5_000.0,
            100.0, 10_000.0,
        ]
    );

    let sample_updates = [
        (SampleBankParamId::TuneSemis, -100.0),
        (SampleBankParamId::AmpGainPct, -1.0),
        (SampleBankParamId::AmpVelocitySensitivityPct, -1.0),
        (SampleBankParamId::FilterCutoffHz, 0.0),
        (SampleBankParamId::FilterResonance, 300.0),
    ];
    for (id, value) in sample_updates {
        assert_eq!(
            engine.set_sample_bank_param_typed(0, id, value),
            ScalarMutation::Changed
        );
    }
    engine.land_live_param_glides();
    assert_eq!(
        sample_scalar_values(&engine, 0),
        [-24.0, 0.0, 0.0, 20.0, 255.0]
    );
}

#[test]
fn typed_scalar_nonfinite_values_reject_without_mutation_or_revision_churn() {
    let mut engine = SynthEngine::new(48_000);
    let before_values = synth_scalar_values(&engine, 0);
    let before_revision = engine.synth_render_revisions[0];
    for id in SynthParamId::ALL {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                engine.set_synth_param_typed(0, id, value),
                ScalarMutation::Rejected
            );
            assert_f32_arrays_bitwise_equal(before_values, synth_scalar_values(&engine, 0));
            assert_eq!(engine.synth_render_revisions[0], before_revision);
        }
    }

    let before_sample_values = sample_scalar_values(&engine, 0);
    for id in SampleBankParamId::ALL {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                engine.set_sample_bank_param_typed(0, id, value),
                ScalarMutation::Rejected
            );
            assert_f32_arrays_bitwise_equal(before_sample_values, sample_scalar_values(&engine, 0));
        }
    }
}

fn synth_scalar_values(engine: &SynthEngine, slot: usize) -> [f32; 14] {
    let synth = engine.instruments[slot];
    [
        synth.amp.gain_pct,
        synth.amp.velocity_sensitivity_pct,
        synth.amp_env.attack_ms,
        synth.amp_env.decay_ms,
        synth.amp_env.sustain_pct,
        synth.amp_env.release_ms,
        synth.filter.cutoff_hz,
        synth.filter.resonance,
        synth.filter.env_amount_pct,
        synth.filter.key_tracking_pct,
        synth.filter_env.attack_ms,
        synth.filter_env.decay_ms,
        synth.filter_env.sustain_pct,
        synth.filter_env.release_ms,
    ]
}

fn sample_scalar_values(engine: &SynthEngine, slot: usize) -> [f32; 5] {
    let bank = &engine.sample_banks[slot];
    [
        bank.tune_semis,
        bank.gain_pct,
        bank.velocity_sensitivity_pct,
        bank.filter_cutoff_hz,
        bank.filter_resonance,
    ]
}

fn assert_f32_arrays_bitwise_equal<const N: usize>(expected: [f32; N], actual: [f32; N]) {
    for (expected, actual) in expected.into_iter().zip(actual) {
        assert_eq!(expected.to_bits(), actual.to_bits());
    }
}
