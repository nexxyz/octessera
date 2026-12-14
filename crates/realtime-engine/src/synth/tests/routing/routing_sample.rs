use super::super::*;
use crate::synth::SampleBankParamId;

#[test]
fn sample_instrument_routes_through_bus_fx_delay_tail() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "sampler".to_string(),
            synth: default_synth_config(),
            mixer: Some(InstrumentMixerConfig {
                route: MixerRoute::FxBus(0),
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume: 100.0,
            }),
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: Some(MixerConfig {
            buses: vec![FxBusConfig {
                slots: vec![FxBusSlotConfig::Config {
                    kind: "delay".to_string(),
                    params: BTreeMap::from([
                        ("timeMs".to_string(), serde_json::json!(1.0)),
                        ("feedback".to_string(), serde_json::json!(0.0)),
                        ("mixPct".to_string(), serde_json::json!(100.0)),
                    ]),
                }],
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume_pct: 100.0,
            }],
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    engine.set_sample_banks(vec![sample_bank(vec![1.0, 0.0, 0.0, 0.0])]);
    engine.note_on(0, 36, 127, 1_000);

    for _ in 0..47 {
        let _ = engine.next_stereo_sample();
    }
    let before_tail = engine.next_sample().abs();
    let tail = engine.next_sample().abs();

    assert!(before_tail < 1.0e-6);
    assert!(
        tail > 0.1,
        "sample routed through delay bus should produce a delayed tail"
    );
}

#[test]
fn sample_instrument_routes_through_bus_fx_slot3_delay_tail() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "sampler".to_string(),
            synth: default_synth_config(),
            mixer: Some(InstrumentMixerConfig {
                route: MixerRoute::FxBus(0),
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume: 100.0,
            }),
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: Some(MixerConfig {
            buses: vec![FxBusConfig {
                slots: vec![
                    FxBusSlotConfig::Kind("none".to_string()),
                    FxBusSlotConfig::Kind("none".to_string()),
                    FxBusSlotConfig::Config {
                        kind: "delay".to_string(),
                        params: BTreeMap::from([
                            ("timeMs".to_string(), serde_json::json!(1.0)),
                            ("feedback".to_string(), serde_json::json!(0.0)),
                            ("mixPct".to_string(), serde_json::json!(100.0)),
                        ]),
                    },
                ],
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume_pct: 100.0,
            }],
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    engine.set_sample_banks(vec![sample_bank(vec![1.0, 0.0, 0.0, 0.0])]);
    engine.note_on(0, 36, 127, 1_000);

    for _ in 0..47 {
        let _ = engine.next_stereo_sample();
    }
    let before_tail = engine.next_sample().abs();
    let tail = engine.next_sample().abs();

    assert!(before_tail < 1.0e-6);
    assert!(tail > 0.1, "slot3 delay bus should produce a delayed tail");
}

#[test]
fn sample_preview_skips_the_slot_bus_and_its_delay_tail() {
    let mut engine = SynthEngine::new(48_000);
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "sampler".to_string(),
            synth: default_synth_config(),
            mixer: Some(InstrumentMixerConfig {
                route: MixerRoute::FxBus(0),
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume: 100.0,
            }),
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: Some(MixerConfig {
            buses: vec![FxBusConfig {
                slots: vec![FxBusSlotConfig::Config {
                    kind: "delay".to_string(),
                    params: BTreeMap::from([
                        ("timeMs".to_string(), serde_json::json!(1.0)),
                        ("feedback".to_string(), serde_json::json!(0.0)),
                        ("mixPct".to_string(), serde_json::json!(100.0)),
                    ]),
                }],
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume_pct: 100.0,
            }],
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    let buffer = SampleBuffer {
        samples: vec![1.0, 0.0, 0.0, 0.0].into(),
        channels: 1,
        sample_rate: 48_000,
    };
    engine.preview_sample(buffer);

    let first = engine.next_stereo_sample();
    for _ in 0..46 {
        let _ = engine.next_stereo_sample();
    }
    let before_tail = engine.next_sample().abs();
    let tail = engine.next_sample().abs();

    assert!(
        first.0 > 0.5 && first.0 == first.1,
        "the preview plays dry and centred: {first:?}"
    );
    assert!(before_tail < 1.0e-6);
    assert!(
        tail < 1.0e-6,
        "the preview must not feed the slot's delay bus"
    );
}

#[test]
fn sample_filter_cutoff_changes_active_voices_but_never_the_preview() {
    let mut dry = sample_filter_engine(20_000.0, 20.0);
    let mut filtered = sample_filter_engine(200.0, 20.0);
    dry.note_on(0, 36, 127, 1_000);
    filtered.note_on(0, 36, 127, 1_000);

    let dry_out = dry.next_sample().abs();
    let filtered_out = filtered.next_sample().abs();
    assert!(dry_out.is_finite());
    assert!(filtered_out.is_finite());
    assert!(filtered_out < dry_out * 0.2);

    let buffer = SampleBuffer {
        samples: vec![1.0, 0.0, 0.0, 0.0].into(),
        channels: 1,
        sample_rate: 48_000,
    };
    let mut dry_preview = sample_filter_engine(20_000.0, 20.0);
    let mut filtered_preview = sample_filter_engine(200.0, 20.0);
    dry_preview.preview_sample(buffer.clone());
    filtered_preview.preview_sample(buffer);

    assert_eq!(dry_preview.next_sample(), filtered_preview.next_sample());
}

#[test]
fn sample_filter_params_update_from_dynamic_control() {
    let mut engine = sample_filter_engine(8_000.0, 20.0);
    engine.set_sample_bank_param_typed(0, SampleBankParamId::FilterCutoffHz, 1234.0);
    engine.set_sample_bank_param_typed(0, SampleBankParamId::FilterResonance, 42.0);
    engine.note_on(0, 36, 127, 1_000);

    assert!(engine.next_sample().is_finite());
}

fn sample_filter_engine(cutoff_hz: f32, resonance: f32) -> SynthEngine {
    let mut engine = SynthEngine::new(48_000);
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "sampler".to_string(),
            synth: default_synth_config(),
            mixer: None,
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    let mut bank = sample_bank(vec![1.0, 0.0, 0.0, 0.0]);
    bank.filter_cutoff_hz = cutoff_hz;
    bank.filter_resonance = resonance;
    engine.set_sample_banks(vec![bank]);
    engine
}
