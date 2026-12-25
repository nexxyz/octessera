use super::engine::FREEZE_INJECT_MS;
use super::{
    default_synth_config, FilterType, FxBusConfig, FxBusSlotConfig, InstrumentMixerConfig,
    InstrumentSlotConfig, InstrumentsConfig, MasterFxConfig, MixerConfig, MixerRoute,
    MomentaryFxTarget, SampleBankConfig, SampleBuffer, SynthEngine, DEFAULT_PAN_POSITIONS,
    INSTRUMENT_SLOT_COUNT,
};
use serde_json::json;
use std::collections::BTreeMap;

mod basics;
mod coverage_compile;
mod coverage_process;
mod dynamics;
mod fx_option_sweep;
mod momentary_buffers;
mod momentary_pitch_filter;
mod routing;
mod routing_active_slots;
mod routing_gating;
mod voices;

/// Every FX kind's config name, as `FxKind::parse` reads it.
pub(super) const FX_KIND_NAMES: [&str; 21] = [
    "none",
    "tremolo",
    "delay",
    "vibrato",
    "chorus",
    "flanger",
    "filter_lfo",
    "wah",
    "reverb",
    "glitch",
    "auto_pan",
    "duck",
    "saturator",
    "distortion",
    "bitcrusher",
    "compressor",
    "eq",
    "vinyl",
    "gate",
    "filter_follow",
    "vocoder",
];

fn sample_bank(samples: Vec<f32>) -> SampleBankConfig {
    let mut bank = SampleBankConfig::default();
    bank.slots[0].buffer = Some(SampleBuffer {
        samples: samples.into(),
        channels: 1,
        sample_rate: 48_000,
    });
    bank
}

pub(super) fn duck_test_engine(with_duck: bool) -> SynthEngine {
    let mut engine = SynthEngine::new(48_000);
    let slot1 = if with_duck {
        FxBusSlotConfig::Config {
            kind: "duck".to_string(),
            params: BTreeMap::from([
                ("source".to_string(), serde_json::json!("I1")),
                ("threshold".to_string(), serde_json::json!(0.01)),
                ("amountPct".to_string(), serde_json::json!(100.0)),
                ("attackMs".to_string(), serde_json::json!(1.0)),
                ("releaseMs".to_string(), serde_json::json!(20.0)),
            ]),
        }
    } else {
        FxBusSlotConfig::Kind("none".to_string())
    };
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![
            InstrumentSlotConfig {
                fm: None,
                pluck: None,
                drum: None,
                kind: "sampler".to_string(),
                synth: default_synth_config(),
                mixer: Some(InstrumentMixerConfig {
                    route: MixerRoute::FxBus(1),
                    pan_pos: DEFAULT_PAN_POSITIONS / 2,
                    volume: 100.0,
                }),
                vibrato: Default::default(),
                voicing: Default::default(),
            },
            InstrumentSlotConfig {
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
            },
        ],
        mixer: Some(MixerConfig {
            buses: vec![
                FxBusConfig {
                    slots: vec![slot1],
                    pan_pos: DEFAULT_PAN_POSITIONS / 2,
                    volume_pct: 100.0,
                },
                FxBusConfig {
                    slots: vec![FxBusSlotConfig::Kind("none".to_string())],
                    pan_pos: DEFAULT_PAN_POSITIONS / 2,
                    volume_pct: 100.0,
                },
            ],
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    engine.set_sample_banks(vec![
        sample_bank(vec![1.0; 512]),
        sample_bank(vec![0.5; 512]),
    ]);
    engine
}
