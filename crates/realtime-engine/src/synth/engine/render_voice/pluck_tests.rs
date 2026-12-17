use super::super::*;
use crate::synth::PluckConfig;

pub(super) fn pluck_slot(cfg: PluckConfig, route: &str) -> InstrumentSlotConfig {
    InstrumentSlotConfig {
        kind: "pluck".into(),
        synth: default_synth_config(),
        fm: None,
        pluck: Some(cfg),
        drum: None,
        mixer: Some(InstrumentMixerConfig {
            route: MixerRoute::from_wire_name(route).unwrap(),
            pan_pos: DEFAULT_PAN_POSITIONS / 2,
            volume: 100.0,
        }),
        vibrato: Default::default(),
        voicing: Default::default(),
    }
}

pub(super) fn pluck_engine(cfg: PluckConfig, sample_rate: u32) -> SynthEngine {
    let mut engine = SynthEngine::new(sample_rate);
    engine.apply_prepared_instrument_owner(
        0,
        prepare_instrument_slot_config(pluck_slot(cfg, "direct")),
        None,
    );
    engine
}

#[test]
fn pluck_starts_immediately_across_midi_range_with_safe_full_delay_ring() {
    let dispersed = |brightness_pct, decay_ms| PluckConfig {
        dispersion_pct: 100,
        brightness_pct,
        decay_ms,
        ..PluckConfig::default()
    };
    let configs = [
        PluckConfig::default(),
        dispersed(0.0, 100.0),
        dispersed(100.0, 5_000.0),
    ];
    for sample_rate in [44_100, 48_000] {
        for (config, cfg) in configs.iter().enumerate() {
            for note in 0_u8..=127 {
                let mut engine = pluck_engine(*cfg, sample_rate);
                engine.note_on(0, note, 127, 10_000);
                let voice = engine.synth_voice_pool.lane(0).unwrap();
                assert!(voice.pluck_voice);
                assert!((3..8192).contains(&voice.pluck.delay));
                let delay = voice.pluck.delay;
                let first = engine.next_sample();
                let at = format!("{sample_rate} Hz config {config} note {note}");
                assert!(first.is_finite() && first.abs() > 1e-9, "{at}");
                for _ in 0..(delay * 3 + 100) {
                    let sample = engine.next_sample();
                    assert!(sample.is_finite() && sample.abs() < 8.0, "{at}");
                }
            }
        }
    }
}

#[test]
fn pluck_loop_repeats_at_its_period_at_both_rates() {
    for sample_rate in [44_100_u32, 48_000] {
        for note in 0_u8..=127 {
            let mut engine = pluck_engine(PluckConfig::default(), sample_rate);
            engine.note_on(0, note, 120, 10_000);
            let voice = engine.synth_voice_pool.lane(0).unwrap();
            let period = sample_rate as f32 / voice.freq_hz;
            let length = voice.pluck.delay * 3 + 512;
            let samples = (0..length)
                .map(|_| engine.next_sample())
                .collect::<Vec<_>>();
            let lag = period.round() as usize;
            let start = lag + 8;
            let count = 256;
            let correlation = (start..start + count)
                .map(|index| samples[index] * samples[index + lag])
                .sum::<f32>();
            assert!(
                correlation.is_finite() && correlation > 0.0,
                "note {note}: {correlation}"
            );
        }
    }
}

#[test]
fn pluck_retrigger_does_not_read_old_ring_and_release_keeps_a_tail() {
    let cfg = PluckConfig::default();
    let mut used = pluck_engine(cfg, 44_100);
    used.note_on(0, 48, 127, 10_000);
    for _ in 0..3_000 {
        used.next_sample();
    }
    used.all_notes_off();
    for _ in 0..44_100 {
        used.next_sample();
    }
    assert_eq!(used.active_voice_count_for_slot(0), 0);
    let mut fresh = pluck_engine(cfg, 44_100);
    for engine in [&mut used, &mut fresh] {
        engine.note_on(0, 69, 100, 10_000);
    }
    for frame in 0..512 {
        assert_eq!(
            used.next_sample().to_bits(),
            fresh.next_sample().to_bits(),
            "frame {frame}"
        );
    }
    used.note_off(0, 69);
    let first_release = used.next_sample();
    assert!(first_release.is_finite());
    assert!(used.synth_voice_pool.lane(0).unwrap().active);
    assert!((0..(44_100 / 10)).any(|_| used.next_sample().abs() > 1e-6));
    for _ in 0..44_100 {
        used.next_sample();
    }
    assert_eq!(used.active_voice_count_for_slot(0), 0);
}

#[test]
fn pluck_short_one_shot_keeps_a_bounded_amp_release() {
    let mut engine = pluck_engine(PluckConfig::default(), 44_100);
    engine.note_on(0, 69, 100, 10);
    for _ in 0..(44_100 / 50) {
        engine.next_sample();
    }
    assert!(engine.synth_voice_pool.lane(0).unwrap().active);
    assert!((0..(44_100 / 10)).any(|_| engine.next_sample().abs() > 1e-6));
    for _ in 0..44_100 {
        engine.next_sample();
    }
    assert_eq!(engine.active_voice_count_for_slot(0), 0);
}

#[test]
fn pluck_type_switch_retires_the_old_string_voice() {
    let cfg = PluckConfig::default();
    let mut engine = pluck_engine(cfg, 44_100);
    engine.note_on(0, 69, 127, 10_000);
    for _ in 0..128 {
        engine.next_sample();
    }
    let mut synth = pluck_slot(cfg, "direct");
    synth.kind = "synth".into();
    synth.pluck = None;
    engine.apply_prepared_instrument_owner(0, prepare_instrument_slot_config(synth), None);
    assert_eq!(engine.active_voice_count_for_slot(0), 0);
    engine.note_on(0, 69, 127, 10_000);
    assert!(!engine.synth_voice_pool.lane(0).unwrap().pluck_voice);
    engine.apply_prepared_instrument_owner(
        0,
        prepare_instrument_slot_config(pluck_slot(cfg, "direct")),
        None,
    );
    assert_eq!(engine.active_voice_count_for_slot(0), 0);
}

#[test]
fn pluck_stolen_ring_does_not_leak_prior_voice_samples() {
    let cfg = PluckConfig::default();
    let mut reused = pluck_engine(cfg, 44_100);
    reused.set_voice_stealing_mode(VoiceStealingMode::Fixed16);
    for note in 60..(60 + MAX_SYNTH_VOICES_PER_SLOT as u8) {
        reused.note_on(0, note, 120, 10_000);
    }
    for _ in 0..1_000 {
        reused.next_sample();
    }
    let ((), allocations, _) =
        crate::synth::test_allocator::count_allocations_and_deallocations(|| {
            reused.note_on(0, 80, 120, 10_000);
        });
    assert_eq!(allocations, 0);
    assert!(reused.profile_snapshot().cumulative_voice_steals >= 1);
    let victim_lane = reused
        .synth_voice_pool
        .slot_lanes(0)
        .unwrap()
        .iter()
        .copied()
        .find(|lane| reused.synth_voice_pool.lane(*lane).unwrap().midi_note == 80)
        .unwrap();
    let mut fresh = pluck_engine(cfg, 44_100);
    fresh.note_on(0, 80, 120, 10_000);
    for frame in 0..256 {
        let a = reused.synth_voice_pool.lane_mut(victim_lane).unwrap();
        let a_ring = reused.synth_voice_rings[victim_lane]
            .as_deref_mut()
            .unwrap();
        let b = fresh.synth_voice_pool.lane_mut(0).unwrap();
        let b_ring = fresh.synth_voice_rings[0].as_deref_mut().unwrap();
        assert_eq!(
            a.pluck.next(a_ring).to_bits(),
            b.pluck.next(b_ring).to_bits(),
            "frame {frame}"
        );
    }
}

#[test]
fn pluck_uses_common_filter_key_tracking_and_bus_fx_route() {
    let mut low = PluckConfig::default();
    low.filter.cutoff_hz = 300.0;
    low.filter.kind = FilterType::Lowpass;
    low.filter.key_tracking_pct = 100.0;
    let mut high = low;
    high.filter.kind = FilterType::Highpass;
    let mut low_engine = pluck_engine(low, 44_100);
    let mut high_engine = pluck_engine(high, 44_100);
    for engine in [&mut low_engine, &mut high_engine] {
        engine.note_on(0, 72, 127, 1_000);
        assert_eq!(
            engine.synth_voice_pool.lane(0).unwrap().filter_key_scale,
            2.0
        );
    }
    let difference: f32 = (0..512)
        .map(|_| (low_engine.next_sample() - high_engine.next_sample()).abs())
        .sum();
    assert!(difference > 0.1);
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
            instruments: vec![pluck_slot(low, route)],
            mixer: Some(bus.clone()),
            pan_positions: DEFAULT_PAN_POSITIONS,
            master_volume: 100.0,
        });
        engine.note_on(0, 72, 127, 1_000);
    }
    let first = direct.next_sample();
    assert!(first.abs() > 1e-9);
    assert!(routed.next_sample().abs() < first.abs() * 0.1);
    assert!((0..256).any(|_| routed.next_sample().abs() > 1e-6));

    let mut static_voice = pluck_engine(PluckConfig::default(), 44_100);
    static_voice.note_on(0, 69, 100, 1_000);
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut output = Vec::new();
    reset_prepare_count_for_test();
    static_voice.render_interleaved_block(128, &mut left, &mut right, &mut output);
    assert_eq!(prepare_count_for_test(), 1);
}
