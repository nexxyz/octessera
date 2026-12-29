use super::super::*;
use crate::synth::{DrumConfig, DrumParamId, DrumSound, ScalarMutation};

pub(super) fn drum_slot(cfg: DrumConfig, route: &str) -> InstrumentSlotConfig {
    InstrumentSlotConfig {
        kind: "drum".into(),
        synth: default_synth_config(),
        fm: None,
        pluck: None,
        drum: Some(cfg),
        mixer: Some(InstrumentMixerConfig {
            route: MixerRoute::from_wire_name(route).unwrap(),
            pan_pos: DEFAULT_PAN_POSITIONS / 2,
            volume: 100.0,
        }),
        vibrato: Default::default(),
        voicing: Default::default(),
    }
}

pub(super) fn drum_engine(cfg: DrumConfig, sample_rate: u32) -> SynthEngine {
    let mut engine = SynthEngine::new(sample_rate);
    engine.apply_prepared_instrument_owner(
        0,
        prepare_instrument_slot_config(drum_slot(cfg, "direct")),
        None,
    );
    engine
}

#[test]
fn drum_defaults_and_all_sounds_are_bounded_across_sample_rates_and_tunes() {
    let cfg = DrumConfig::default();
    assert_eq!(cfg.voices.map(|voice| voice.sound), DrumSound::ALL);
    assert_eq!(
        cfg.voices.map(|voice| voice.decay_ms),
        [420.0, 220.0, 85.0, 650.0, 500.0, 320.0, 240.0, 95.0]
    );
    for rate in [44_100, 48_000] {
        for voice in 0..8 {
            for tune in [-2400_i16, 0, 2400] {
                let mut engine = drum_engine(cfg.clone(), rate);
                engine.pad_hit(0, voice, 0, tune, 120, None);
                let hit = engine.synth_voice_pool.lane(0).unwrap();
                assert!(hit.active && hit.drum_voice);
                assert!(hit.drum.inc1.is_finite() && hit.drum.inc1 > 0.0 && hit.drum.inc1 <= 0.45);
                let first = engine.next_sample();
                assert!(
                    first.is_finite() && first.abs() > 1e-9,
                    "{rate} {voice} {tune}"
                );
                for _ in 0..(rate / 2) {
                    let sample = engine.next_sample();
                    assert!(
                        sample.is_finite() && sample.abs() < 8.0,
                        "{rate} {voice} {tune}"
                    );
                }
            }
        }
    }
}

#[test]
fn drum_hits_coexist_note_off_does_not_choke_and_source_resets_on_steal() {
    let mut engine = drum_engine(DrumConfig::default(), 44_100);
    engine.pad_hit(0, 0, 0, 0, 120, None);
    for _ in 0..32 {
        engine.next_sample();
    }
    engine.pad_hit(0, 1, 0, 0, 120, None);
    assert_eq!(engine.active_voice_count_for_slot(0), 2);
    engine.note_off(0, 36);
    assert_eq!(engine.active_voice_count_for_slot(0), 2);
    assert!((0..512).any(|_| engine.next_sample().abs() > 1e-5));
    for _ in 0..(44_100 * 3) {
        engine.next_sample();
    }
    assert_eq!(engine.active_voice_count_for_slot(0), 0);
    engine.set_voice_stealing_mode(VoiceStealingMode::Fixed64);
    for _ in 0..SLOT_MAX_VOICES_DEFAULT {
        engine.pad_hit(0, 3, 0, 0, 120, None);
    }
    for _ in 0..64 {
        engine.next_sample();
    }
    let before = engine.profile_snapshot().cumulative_voice_steals;
    engine.pad_hit(0, 7, 0, 0, 120, None);
    assert_eq!(
        engine.profile_snapshot().cumulative_voice_steals,
        before + 1
    );
    let replaced = engine
        .synth_voice_pool
        .slot_lanes(0)
        .unwrap()
        .iter()
        .find_map(|lane| {
            engine
                .synth_voice_pool
                .lane(*lane)
                .filter(|voice| voice.drum.sound == DrumSound::Rim)
        })
        .unwrap();
    assert_eq!(replaced.drum.elapsed, 0);
}

#[test]
fn drum_next_hit_scalars_preserve_active_hit_and_other_kit_voices() {
    let mut engine = drum_engine(DrumConfig::default(), 44_100);
    engine.pad_hit(0, 2, 0, 0, 120, None);
    for _ in 0..128 {
        engine.next_sample();
    }
    let old = *engine.synth_voice_pool.lane(0).unwrap();
    let other = engine.drum_voices[0][3];
    let revision = engine.synth_render_revisions[0];
    for (param, value) in [
        (DrumParamId::TuneSemis, 12.0),
        (DrumParamId::DecayMs, 900.0),
        (DrumParamId::TonePct, 15.0),
        (DrumParamId::AttackMs, 20.0),
        (DrumParamId::SweepSemis, 35.0),
        (DrumParamId::SweepMs, 180.0),
        (DrumParamId::NoiseMixPct, 65.0),
        (DrumParamId::LevelPct, 70.0),
    ] {
        assert_eq!(
            engine.set_drum_param_typed(0, 2, param, value),
            ScalarMutation::Changed
        );
    }
    let held = engine.synth_voice_pool.lane(0).unwrap();
    assert_eq!(held.drum.elapsed, old.drum.elapsed);
    assert_eq!(
        held.drum.decay_step.to_bits(),
        old.drum.decay_step.to_bits()
    );
    assert_eq!(engine.drum_voices[0][3].decay_ms, other.decay_ms);
    assert_eq!(engine.drum_voices[0][3].level_pct, other.level_pct);
    assert_eq!(engine.synth_render_revisions[0], revision);
    engine.pad_hit(0, 2, 0, 0, 120, None);
    let new_hit = engine.synth_voice_pool.lane(1).unwrap();
    assert_eq!(new_hit.drum.attack_frames, 882);
    assert!(new_hit.drum.decay_step > old.drum.decay_step);
    assert_eq!(new_hit.drum.sweep_remaining, 7_938);
    assert_eq!(new_hit.drum.noise_mix, 0.65);
    assert_eq!(new_hit.drum.level, 0.7);
    assert_eq!(engine.active_voice_count_for_slot(0), 2);
}

#[test]
fn drum_new_voice_scalar_paths_are_strict_and_clamp_only_the_selected_voice() {
    for (path, id) in [
        ("drum.sweepSemis", DrumParamId::SweepSemis),
        ("drum.sweepMs", DrumParamId::SweepMs),
        ("drum.noiseMixPct", DrumParamId::NoiseMixPct),
        ("drum.levelPct", DrumParamId::LevelPct),
    ] {
        assert_eq!(DrumParamId::from_path(path), Some(id));
        assert!(DrumParamId::from_path(&format!("{path}Extra")).is_none());
    }
    let mut engine = drum_engine(DrumConfig::default(), 44_100);
    assert_eq!(DrumParamId::ALL.len(), 18);
    assert!(DrumParamId::ALL[..8]
        .iter()
        .copied()
        .all(DrumParamId::is_voice_param));
    assert!(DrumParamId::ALL[8..]
        .iter()
        .copied()
        .all(|id| !id.is_voice_param()));
    assert_eq!(
        engine.set_drum_param_typed(0, 1, DrumParamId::SweepSemis, 99.0),
        ScalarMutation::Changed
    );
    assert_eq!(engine.drum_voices[0][1].sweep_semis, 36);
    assert_eq!(engine.drum_voices[0][0].sweep_semis, 24);
    assert_eq!(
        engine.set_drum_param_typed(0, 1, DrumParamId::SweepMs, f32::INFINITY),
        ScalarMutation::Rejected
    );
    assert_eq!(
        engine.set_drum_param_typed(0, 1, DrumParamId::LevelPct, -10.0),
        ScalarMutation::Changed
    );
    assert_eq!(engine.drum_voices[0][1].level_pct, 0.0);
    assert_eq!(
        engine.set_drum_param_typed(0, 8, DrumParamId::LevelPct, 50.0),
        ScalarMutation::Rejected
    );
}

#[test]
fn drum_sweep_zero_time_has_no_excursion_and_voice_controls_change_new_hit_timbre() {
    let mut config = DrumConfig::default();
    config.voices[0].sweep_semis = 36;
    config.voices[0].sweep_ms = 0.0;
    let mut no_sweep = drum_engine(config.clone(), 44_100);
    let mut neutral = DrumConfig::default();
    neutral.voices[0].sweep_semis = 0;
    neutral.voices[0].sweep_ms = 0.0;
    let mut baseline = drum_engine(neutral, 44_100);
    no_sweep.pad_hit(0, 0, 0, 0, 120, None);
    baseline.pad_hit(0, 0, 0, 0, 120, None);
    let hit = no_sweep.synth_voice_pool.lane(0).unwrap();
    assert_eq!(hit.drum.sweep_remaining, 0);
    assert_eq!(
        hit.drum.inc1.to_bits(),
        baseline
            .synth_voice_pool
            .lane(0)
            .unwrap()
            .drum
            .inc1
            .to_bits()
    );

    let mut low_noise = config.clone();
    low_noise.voices[0].sweep_semis = 0;
    low_noise.voices[0].noise_mix_pct = 0.0;
    let mut high_noise = low_noise.clone();
    high_noise.voices[0].noise_mix_pct = 100.0;
    let mut quiet = low_noise.clone();
    quiet.voices[0].level_pct = 25.0;
    let mut tone = drum_engine(low_noise, 44_100);
    let mut noise = drum_engine(high_noise, 44_100);
    let mut attenuated = drum_engine(quiet, 44_100);
    for engine in [&mut tone, &mut noise, &mut attenuated] {
        engine.pad_hit(0, 0, 0, 0, 120, None);
    }
    let tone_sample = tone.next_sample();
    let noise_sample = noise.next_sample();
    let quiet_sample = attenuated.next_sample();
    assert_ne!(tone_sample.to_bits(), noise_sample.to_bits());
    assert!((quiet_sample - tone_sample * 0.25).abs() < 1e-7);
}

#[test]
fn drum_prepared_and_scalar_next_hit_controls_match_without_morphing_first_hit() {
    let cfg = DrumConfig::default();
    let mut prepared = drum_engine(cfg.clone(), 44_100);
    let mut live = drum_engine(cfg.clone(), 44_100);
    for engine in [&mut prepared, &mut live] {
        engine.pad_hit(0, 2, 0, -1200, 120, None);
        for _ in 0..128 {
            engine.next_sample();
        }
    }
    let previous = *live.synth_voice_pool.lane(0).unwrap();
    let mut patch = cfg;
    patch.voices[2].tune_semis = 12;
    patch.voices[2].decay_ms = 700.0;
    patch.voices[2].tone_pct = 20.0;
    patch.voices[2].attack_ms = 8.0;
    prepared.apply_prepared_instrument_owner(
        0,
        prepare_instrument_slot_config(drum_slot(patch, "direct")),
        None,
    );
    for (param, value) in [
        (DrumParamId::TuneSemis, 12.0),
        (DrumParamId::DecayMs, 700.0),
        (DrumParamId::TonePct, 20.0),
        (DrumParamId::AttackMs, 8.0),
    ] {
        assert_eq!(
            live.set_drum_param_typed(0, 2, param, value),
            ScalarMutation::Changed
        );
    }
    for engine in [&prepared, &live] {
        let first = engine.synth_voice_pool.lane(0).unwrap();
        assert_eq!(first.drum.elapsed, previous.drum.elapsed);
        assert_eq!(first.drum.inc1.to_bits(), previous.drum.inc1.to_bits());
        assert_eq!(first.drum.phase1.to_bits(), previous.drum.phase1.to_bits());
    }
    for engine in [&mut prepared, &mut live] {
        engine.pad_hit(0, 2, 0, 500, 100, None);
    }
    assert_eq!(
        prepared
            .synth_voice_pool
            .lane(1)
            .unwrap()
            .drum
            .inc1
            .to_bits(),
        live.synth_voice_pool.lane(1).unwrap().drum.inc1.to_bits()
    );
    for _ in 0..512 {
        assert_eq!(
            prepared.next_sample().to_bits(),
            live.next_sample().to_bits()
        );
    }
}

#[test]
fn drum_uses_common_filter_and_bus_and_live_slot_gain() {
    let mut low = DrumConfig::default();
    low.filter.cutoff_hz = 300.0;
    low.filter.kind = FilterType::Lowpass;
    let mut high = low.clone();
    high.filter.kind = FilterType::Highpass;
    let mut low_engine = drum_engine(low.clone(), 44_100);
    let mut high_engine = drum_engine(high, 44_100);
    for engine in [&mut low_engine, &mut high_engine] {
        engine.pad_hit(0, 1, 0, 0, 120, None);
    }
    let difference: f32 = (0..512)
        .map(|_| (low_engine.next_sample() - high_engine.next_sample()).abs())
        .sum();
    assert!(difference > 0.01);
    let bus = MixerConfig {
        buses: vec![FxBusConfig {
            slots: vec![FxBusSlotConfig::Config {
                kind: "delay".into(),
                params: [
                    ("timeMs".into(), serde_json::json!(2.0)),
                    ("mixPct".into(), serde_json::json!(100.0)),
                ]
                .into_iter()
                .collect(),
            }],
            pan_pos: DEFAULT_PAN_POSITIONS / 2,
            volume_pct: 100.0,
        }],
        master: None,
    };
    let mut direct = SynthEngine::new(44_100);
    let mut routed = SynthEngine::new(44_100);
    for (engine, route) in [(&mut direct, "direct"), (&mut routed, "fx_bus_1")] {
        engine.set_instruments(InstrumentsConfig {
            instruments: vec![drum_slot(low.clone(), route)],
            mixer: Some(bus.clone()),
            pan_positions: DEFAULT_PAN_POSITIONS,
            master_volume: 100.0,
        });
        engine.pad_hit(0, 1, 0, 0, 127, None);
    }
    let first = direct.next_sample();
    assert!(first.abs() > 1e-9);
    assert!(routed.next_sample().abs() < first.abs() * 0.1);
    assert!((0..256).any(|_| routed.next_sample().abs() > 1e-7));
    assert_eq!(
        direct.set_drum_param_typed(0, 0, DrumParamId::AmpGainPct, 0.0),
        ScalarMutation::Changed
    );
    direct.land_live_param_glides();
    assert!(direct.synth_voice_pool.lane(0).unwrap().active);
    assert_eq!(direct.next_sample(), 0.0);
}

/// A note-off of a drum hit's pitch fades it out through the kit's 30 ms release instead of its
/// full decay, and leaves the slot's other pitches alone.
#[test]
fn a_note_off_cuts_a_drum_hit_of_its_pitch_through_the_release() {
    let mut cut = drum_engine(DrumConfig::default(), 44_100);
    let mut kept = drum_engine(DrumConfig::default(), 44_100);
    for engine in [&mut cut, &mut kept] {
        engine.pad_hit(0, 0, 0, 0, 120, None);
    }
    let note = cut.synth_voice_pool.lane(0).unwrap().midi_note;
    cut.note_off(0, note.wrapping_add(1));
    assert!(cut.synth_voice_pool.lane(0).unwrap().active);
    cut.note_off(0, note);
    let mut previous = 0.0_f32;
    for _ in 0..(44_100 / 20) {
        let sample = cut.next_sample();
        assert!(
            (sample - previous).abs() < 0.5,
            "the cut clicks: {previous} to {sample}"
        );
        previous = sample;
        kept.next_sample();
    }
    assert!(!cut.synth_voice_pool.lane(0).unwrap().active);
    assert!(kept.synth_voice_pool.lane(0).unwrap().active);
}

/// A pad's release ends its own hit, not another pad's hit that lands on the same note.
#[test]
fn a_pad_release_ends_only_its_own_hit() {
    let mut engine = drum_engine(DrumConfig::default(), 44_100);
    engine.pad_hit(0, 0, 0, 0, 120, None);
    let note = engine.synth_voice_pool.lane(0).unwrap().midi_note;
    engine.pad_hit(0, 1, 1, 0, 120, None);
    let other = engine.synth_voice_pool.lane(1).unwrap().midi_note;
    let cents = (i16::from(note) - i16::from(other)) * 100;
    engine.pad_hit(0, 1, 1, cents, 120, None);
    let same_note_lane = (0..4)
        .find(|lane| {
            engine.synth_voice_pool.lane(*lane).is_some_and(|voice| {
                voice.active && voice.drum_kit_voice == 1 && voice.midi_note == note
            })
        })
        .expect("pad 2 sounds on pad 1's note");
    engine.pad_release(0, 0, 0);
    for _ in 0..(44_100 / 20) {
        engine.next_sample();
    }
    assert!(!engine.synth_voice_pool.lane(0).unwrap().active);
    assert!(engine.synth_voice_pool.lane(same_note_lane).unwrap().active);
}

/// A pad's release ends the hit that pad struck even after the kit voice's Tune moved, and leaves the
/// same voice's hit from another pad ringing.
#[test]
fn a_pad_release_ends_its_own_hit_after_a_tune_change() {
    let mut engine = drum_engine(DrumConfig::default(), 44_100);
    engine.pad_hit(0, 0, 3, 0, 120, None);
    engine.pad_hit(0, 0, 4, 0, 120, None);
    engine.drum_voices[0][0].tune_semis += 5;
    engine.pad_release(0, 0, 3);
    let releasing = |engine: &SynthEngine, pad: u8| {
        (0..2)
            .filter_map(|lane| engine.synth_voice_pool.lane(lane))
            .find(|voice| voice.active && voice.drum_pad == pad)
            .map(|voice| voice.amp_env.is_releasing())
    };
    assert_eq!(releasing(&engine, 3), Some(true));
    assert_eq!(releasing(&engine, 4), Some(false));
}

#[test]
fn drum_key_tracking_follows_each_sound_from_its_own_note() {
    let mut cfg = DrumConfig::default();
    cfg.filter.key_tracking_pct = 100.0;
    cfg.voices[2].tune_semis = 12;
    for (pad, cents, expected) in [(0, 0, 1.0), (6, 0, 1.0), (6, -1200, 0.5), (2, 0, 2.0)] {
        let mut engine = drum_engine(cfg.clone(), 48_000);
        engine.pad_hit(0, pad, 0, cents, 120, None);
        let hit = engine.synth_voice_pool.lane(0).unwrap();
        assert!(
            (hit.filter_key_scale - expected).abs() < 1e-4,
            "pad {pad} cents {cents}: {}",
            hit.filter_key_scale
        );
    }
}

#[test]
fn a_drum_hit_bent_past_the_increment_cap_comes_back_to_its_own_pitch() {
    use crate::synth::drum_state::DrumState;
    let voice = DrumSound::Kick.default_voice();
    let mut bent = DrumState::note_on(voice, 0, 100, 0, 48_000);
    let mut plain = bent;
    bent.bend_to(16.0);
    bent.bend_to(1.0);
    for _ in 0..64 {
        assert_eq!(bent.next().to_bits(), plain.next().to_bits());
    }
}
