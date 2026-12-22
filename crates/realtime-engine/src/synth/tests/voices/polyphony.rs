use super::*;

/// Slots 0 and 1 are synths, the rest samplers; every sampler key has a sample with a long
/// Release, so a released sample voice keeps sounding while it fades.
fn mixed_engine(mode: VoiceStealingMode) -> SynthEngine {
    let mut engine = multi_slot_sample_voice_engine();
    for slot in 0..2 {
        engine.apply_prepared_instrument_owner(
            slot,
            prepare_instrument_slot_config(InstrumentSlotConfig {
                fm: None,
                pluck: None,
                drum: None,
                kind: "synth".into(),
                synth: default_synth_config(),
                mixer: None,
                vibrato: Default::default(),
                voicing: Default::default(),
            }),
            None,
        );
    }
    let mut bank = SampleBankConfig::default();
    bank.shape.amp_env.release_ms = 5_000.0;
    for sample in &mut bank.slots {
        sample.buffer = Some(SampleBuffer {
            samples: vec![0.5; 96_000].into(),
            channels: 1,
            sample_rate: 48_000,
        });
    }
    engine.set_sample_banks(vec![bank; INSTRUMENT_SLOT_COUNT]);
    engine.set_voice_stealing_mode(mode);
    engine
}

fn sounding_total(engine: &SynthEngine) -> usize {
    let snapshot = engine.profile_snapshot();
    snapshot.active_synth_voices + snapshot.active_sample_voices
}

fn render_ms(engine: &mut SynthEngine, ms: usize) {
    for _ in 0..(48 * ms) {
        engine.next_stereo_sample();
    }
}

#[test]
fn fixed_polyphony_counts_sampler_voices_with_the_synth_voices() {
    for (mode, budget) in [
        (VoiceStealingMode::Fixed32, 32),
        (VoiceStealingMode::Fixed64, 64),
    ] {
        let mut engine = mixed_engine(mode);
        for slot in [0, 4, 5, 6, 7] {
            engine.set_glide_unison_param(slot, crate::synth::GlideUnisonParamId::MaxVoices, 16.0);
        }
        for note in 0..16 {
            engine.note_on(0, 48 + note as u8, 100, 60_000);
            for slot in 4..8 {
                engine.note_on(slot, 36 + note as u8, 100, 60_000);
            }
        }
        engine.render_through_steal_fades();
        assert_eq!(sounding_total(&engine), budget, "{mode:?}");
        assert!(engine.active_sample_voice_count_for_slot(4) >= 1);
        assert!(engine.active_voice_count_for_slot(0) >= 1);
    }
}

#[test]
fn a_full_sampler_steals_a_releasing_voice_before_an_older_held_one() {
    let mut engine = mixed_engine(VoiceStealingMode::AutoBalanced);
    for note in 0..SLOT_MAX_VOICES_DEFAULT {
        engine.note_on(4, 36 + note as u8, 100, 60_000);
        render_ms(&mut engine, 5);
    }
    render_ms(&mut engine, 40);
    engine.note_off(4, 40);
    render_ms(&mut engine, 5);
    assert_eq!(engine.sample_lane_state(4), (true, true, false));

    engine.note_on(4, 36, 100, 60_000);
    assert_eq!(
        engine.sample_lane_state(4),
        (true, true, true),
        "the releasing voice makes way"
    );
    assert_eq!(engine.sample_lane_state(0), (true, false, false));
}

/// A steal weighs how loud a voice plays through its slot's gain: a Sampler at Gain 100% holding
/// half its envelope plays louder than a synth at Gain 100% and full envelope under the synth
/// headroom, so a synth voice makes way.
#[test]
fn a_steal_takes_the_voice_that_plays_quietest_through_its_slot_gain() {
    let mut engine = mixed_engine(VoiceStealingMode::Fixed32);
    let mut bank = SampleBankConfig {
        gain_pct: 100.0,
        ..SampleBankConfig::default()
    };
    bank.shape.amp_env.attack_ms = 0.0;
    bank.shape.amp_env.decay_ms = 1.0;
    bank.shape.amp_env.sustain_pct = 50.0;
    for sample in &mut bank.slots {
        sample.buffer = Some(SampleBuffer {
            samples: vec![0.5; 96_000].into(),
            channels: 1,
            sample_rate: 48_000,
        });
    }
    engine.set_sample_banks(vec![bank; INSTRUMENT_SLOT_COUNT]);
    let mut synth = default_synth_config();
    synth.amp.gain_pct = 100.0;
    synth.amp_env.attack_ms = 0.0;
    synth.amp_env.sustain_pct = 100.0;
    engine.apply_prepared_instrument_owner(
        0,
        prepare_instrument_slot_config(InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "synth".into(),
            synth,
            mixer: None,
            vibrato: Default::default(),
            voicing: Default::default(),
        }),
        None,
    );
    for note in 0..8 {
        engine.note_on(0, 60 + note, 127, 60_000);
        for slot in 2..5 {
            engine.note_on(slot, 36 + note, 127, 60_000);
        }
    }
    render_ms(&mut engine, 100);
    engine.note_on(7, 50, 127, 60_000);
    engine.render_through_steal_fades();
    assert_eq!(engine.active_voice_count_for_slot(0), 7);
    for slot in 2..5 {
        assert_eq!(engine.active_sample_voice_count_for_slot(slot), 8);
    }
}

#[test]
fn cpu_guard_auto_sheds_sampler_voices_under_load() {
    let mut engine = mixed_engine(VoiceStealingMode::AutoHard);
    for _ in 0..40 {
        engine.set_runtime_load_ratio(2.0);
    }
    for slot in 2..INSTRUMENT_SLOT_COUNT {
        for note in 0..SLOT_MAX_VOICES_DEFAULT {
            engine.note_on(slot as u8, 36 + note as u8, 100, 60_000);
        }
    }
    engine.render_through_steal_fades();
    let played = (INSTRUMENT_SLOT_COUNT - 2) * SLOT_MAX_VOICES_DEFAULT;
    let budget = engine.audio_load_status().voice_budget;
    assert!(budget < played);
    assert_eq!(sounding_total(&engine), budget);
    assert_eq!(
        engine.profile_snapshot().cumulative_voice_steals,
        (played - budget) as u64
    );
}

/// The routing-tree callback only finishes blocks the workers rendered, so CPU Guard Auto follows
/// the workers' own render share there, as the inline render's load ratio does on desktop.
#[cfg(feature = "routing-tree-executor")]
#[test]
fn cpu_guard_auto_follows_the_routing_tree_workers_load() {
    let mut engine = mixed_engine(VoiceStealingMode::AutoHard);
    for slot in 0..2 {
        for note in 0..SLOT_MAX_VOICES_DEFAULT {
            engine.note_on(slot as u8, 48 + note as u8, 100, 60_000);
        }
    }
    for slot in 2..INSTRUMENT_SLOT_COUNT {
        for note in 0..SLOT_MAX_VOICES_DEFAULT {
            engine.note_on(slot as u8, 36 + note as u8, 100, 60_000);
        }
    }
    engine.observe_worker_utilization(1_200_000);
    engine.set_runtime_load_ratio(0.0);
    engine.render_through_steal_fades();
    let start = crate::synth::AutoStartLoads::RASPBERRY_LATENCY.hard_start;
    assert_eq!(
        sounding_total(&engine),
        (64.0 * start / 1.2).floor() as usize
    );
}

#[test]
fn polyphony_none_holds_each_instrument_to_its_limit_but_sheds_nothing_for_load() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_voice_stealing_mode(VoiceStealingMode::None);
    for _ in 0..20 {
        engine.set_runtime_load_ratio(2.0);
    }

    for note in 0..SLOT_MAX_VOICES_DEFAULT + 8 {
        engine.note_on(0, 30 + note as u8, 100, 5_000);
    }
    engine.render_through_steal_fades();
    for slot in 1..INSTRUMENT_SLOT_COUNT {
        for note in 0..SLOT_MAX_VOICES_DEFAULT {
            engine.note_on(slot as u8, 48 + note as u8, 100, 5_000);
        }
    }
    for _ in 0..20 {
        engine.set_runtime_load_ratio(2.0);
    }
    engine.render_through_steal_fades();

    assert_eq!(
        engine.active_voice_count_for_slot(0),
        SLOT_MAX_VOICES_DEFAULT
    );
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 8);
    assert_eq!(
        engine.profile_snapshot().active_synth_voices,
        INSTRUMENT_SLOT_COUNT * SLOT_MAX_VOICES_DEFAULT
    );
}

#[test]
fn polyphony_none_holds_a_sampler_to_its_limit_too() {
    let mut engine = mixed_engine(VoiceStealingMode::None);
    for note in 0..SLOT_MAX_VOICES_DEFAULT + 3 {
        engine.note_on(4, 36 + note as u8, 100, 60_000);
    }
    engine.render_through_steal_fades();
    assert_eq!(
        engine.active_sample_voice_count_for_slot(4),
        SLOT_MAX_VOICES_DEFAULT
    );
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 3);
}
