mod fx_slots;

use crate::scenario::{IsolatedFx, Scenario};
use fx_slots::{fx_slot, master_fx_slot};
use realtime_engine::synth::{
    default_synth_config, FxBusConfig, FxBusSlotConfig, InstrumentMixerConfig,
    InstrumentSlotConfig, InstrumentsConfig, MasterFxConfig, MixerConfig, MixerRoute,
    BUS_SLOTS_PER_BUS, DEFAULT_PAN_POSITIONS, INSTRUMENT_SLOT_COUNT,
};
use serde_json::json;
use std::collections::BTreeMap;

pub(crate) fn bench_config(scenario: Scenario) -> InstrumentsConfig {
    match scenario {
        Scenario::Mixed => mixed_config(),
        Scenario::Synth | Scenario::Dense => direct_config("synth"),
        Scenario::Fx => fx_config(),
        Scenario::FxIsolation(fx) => fx_isolation_config(fx),
        Scenario::FxSource(scenario) => fx_source_config(scenario.fx),
        Scenario::MasterIsolation(fx) => master_isolation_config(fx),
        Scenario::Sample => sample_config("direct", None),
        Scenario::SampleFx => sample_fx_config(),
        Scenario::SamplePreview => direct_config("synth"),
    }
}

fn mixed_config() -> InstrumentsConfig {
    let synth = default_synth_config();
    let instruments = (0..INSTRUMENT_SLOT_COUNT)
        .map(|idx| instrument("synth", synth, &format!("fx_bus_{}", (idx % 4) + 1), idx))
        .collect();

    InstrumentsConfig {
        instruments,
        mixer: Some(MixerConfig {
            buses: vec![
                bus("delay", [("timeMs", json!(180.0)), ("mixPct", json!(25.0))]),
                bus("chorus", [("rateHz", json!(0.7)), ("mixPct", json!(35.0))]),
                bus(
                    "filter_lfo",
                    [("rateHz", json!(0.4)), ("depthPct", json!(55.0))],
                ),
                bus(
                    "saturator",
                    [("drive", json!(1.8)), ("mixPct", json!(45.0))],
                ),
            ],
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    }
}

fn direct_config(kind: &str) -> InstrumentsConfig {
    let synth = default_synth_config();
    let instruments = (0..INSTRUMENT_SLOT_COUNT)
        .map(|idx| instrument(kind, synth, "direct", idx))
        .collect();
    instruments_config(instruments, None)
}

fn fx_config() -> InstrumentsConfig {
    let synth = default_synth_config();
    let instruments = (0..INSTRUMENT_SLOT_COUNT)
        .map(|idx| instrument("synth", synth, &format!("fx_bus_{}", (idx % 4) + 1), idx))
        .collect();

    instruments_config(
        instruments,
        Some(MixerConfig {
            buses: vec![
                bus_pair(
                    fx("delay", [("timeMs", json!(180.0)), ("mixPct", json!(25.0))]),
                    fx("chorus", [("rateHz", json!(0.7)), ("mixPct", json!(35.0))]),
                ),
                bus_pair(
                    fx(
                        "filter_lfo",
                        [("rateHz", json!(0.4)), ("depthPct", json!(55.0))],
                    ),
                    fx(
                        "tremolo",
                        [("rateHz", json!(4.0)), ("depthPct", json!(45.0))],
                    ),
                ),
                bus_pair(
                    fx(
                        "reverb",
                        [
                            ("decay", json!(0.72)),
                            ("damp", json!(0.35)),
                            ("mixPct", json!(30.0)),
                        ],
                    ),
                    fx(
                        "auto_pan",
                        [("rateHz", json!(0.5)), ("depthPct", json!(70.0))],
                    ),
                ),
                bus_pair(
                    fx(
                        "compressor",
                        [("thresholdDb", json!(-24.0)), ("ratio", json!(4.0))],
                    ),
                    fx(
                        "eq",
                        [("lowGainDb", json!(1.5)), ("highGainDb", json!(2.0))],
                    ),
                ),
            ],
            master: Some(MasterFxConfig {
                slots: vec![fx(
                    "compressor",
                    [("thresholdDb", json!(-18.0)), ("ratio", json!(3.0))],
                )],
            }),
        }),
    )
}

fn fx_isolation_config(fx_kind: Option<IsolatedFx>) -> InstrumentsConfig {
    isolation_config(
        "synth",
        "fx_bus_1",
        Some(MixerConfig {
            buses: vec![FxBusConfig {
                slots: fx_kind.map(fx_slot).into_iter().collect(),
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume_pct: 100.0,
            }],
            master: None,
        }),
    )
}

fn fx_source_config(fx_kind: Option<IsolatedFx>) -> InstrumentsConfig {
    let mut config = fx_isolation_config(fx_kind);
    config.instruments.push(instrument(
        "synth",
        default_synth_config(),
        "direct",
        DEFAULT_PAN_POSITIONS / 2,
    ));
    config
}

fn master_isolation_config(fx_kind: Option<IsolatedFx>) -> InstrumentsConfig {
    let master = fx_kind.map(|kind| MasterFxConfig {
        slots: vec![master_fx_slot(kind)],
    });
    isolation_config(
        "synth",
        "direct",
        Some(MixerConfig {
            buses: vec![],
            master,
        }),
    )
}

fn sample_fx_config() -> InstrumentsConfig {
    sample_config(
        "fx_bus_1",
        Some(MixerConfig {
            buses: vec![bus(
                "delay",
                [
                    ("timeMs", json!(180.0)),
                    ("mixPct", json!(25.0)),
                    ("feedback", json!(0.35)),
                ],
            )],
            master: None,
        }),
    )
}

fn sample_config(route: &str, mixer: Option<MixerConfig>) -> InstrumentsConfig {
    isolation_config("sampler", route, mixer)
}

fn isolation_config(kind: &str, route: &str, mixer: Option<MixerConfig>) -> InstrumentsConfig {
    instruments_config(
        vec![instrument(
            kind,
            default_synth_config(),
            route,
            DEFAULT_PAN_POSITIONS / 2,
        )],
        mixer,
    )
}

fn instruments_config(
    instruments: Vec<InstrumentSlotConfig>,
    mixer: Option<MixerConfig>,
) -> InstrumentsConfig {
    InstrumentsConfig {
        instruments,
        mixer,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    }
}

fn instrument(
    kind: &str,
    synth: realtime_engine::synth::SynthConfig,
    route: &str,
    pan_pos: usize,
) -> InstrumentSlotConfig {
    InstrumentSlotConfig {
        fm: None,
        pluck: None,
        drum: None,
        kind: kind.to_string(),
        synth,
        mixer: Some(InstrumentMixerConfig {
            route: MixerRoute::from_wire_name(route).expect("known bench route"),
            pan_pos: pan_pos % DEFAULT_PAN_POSITIONS,
            volume: 100.0,
        }),
        vibrato: Default::default(),
        voicing: Default::default(),
    }
}

fn bus<const N: usize>(kind: &str, params: [(&str, serde_json::Value); N]) -> FxBusConfig {
    FxBusConfig {
        slots: vec![fx(kind, params)],
        pan_pos: DEFAULT_PAN_POSITIONS / 2,
        volume_pct: 100.0,
    }
}

fn bus_pair(first: FxBusSlotConfig, second: FxBusSlotConfig) -> FxBusConfig {
    FxBusConfig {
        slots: vec![first, second]
            .into_iter()
            .take(BUS_SLOTS_PER_BUS)
            .collect(),
        pan_pos: DEFAULT_PAN_POSITIONS / 2,
        volume_pct: 100.0,
    }
}

fn fx<const N: usize>(kind: &str, params: [(&str, serde_json::Value); N]) -> FxBusSlotConfig {
    FxBusSlotConfig::Config {
        kind: kind.to_string(),
        params: params
            .into_iter()
            .map(|(key, value)| (key.to_string(), value))
            .collect::<BTreeMap<_, _>>(),
    }
}
