use realtime_engine::synth::{DspRuntimeConfig, FxParamId, MomentaryFxTarget};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuntimeMomentaryFxTarget {
    Global,
    FxBus { index: usize },
    Instrument { index: usize },
}

impl From<&RuntimeMomentaryFxTarget> for MomentaryFxTarget {
    fn from(target: &RuntimeMomentaryFxTarget) -> Self {
        match *target {
            RuntimeMomentaryFxTarget::Global => Self::Global,
            RuntimeMomentaryFxTarget::FxBus { index } => Self::FxBus { index },
            RuntimeMomentaryFxTarget::Instrument { index } => Self::Instrument { index },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuntimeAudioCommand {
    SetAudioConfig {
        revision: u64,
        #[serde(default, rename = "requestId", skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        generation: u64,
        config: Value,
    },
    SetDspConfig {
        generation: u64,
        config: DspRuntimeConfig,
    },
    SetMasterVolume {
        generation: u64,
        #[serde(rename = "volumePct")]
        volume_pct: f32,
    },
    SetInstrumentMixer {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        generation: u64,
        #[serde(default, rename = "volumePct")]
        volume_pct: Option<f32>,
        #[serde(default, rename = "pan")]
        pan_pos: Option<usize>,
    },
    SetInstrumentSlot {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        generation: u64,
        config: Value,
    },
    SetFxBusMixer {
        #[serde(rename = "busIndex")]
        bus_index: usize,
        generation: u64,
        #[serde(default, rename = "pan")]
        pan_pos: Option<usize>,
        #[serde(default, rename = "volumePct")]
        volume_pct: Option<f32>,
    },
    SetSynthParam {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        generation: u64,
        path: String,
        value: f32,
    },
    SetFmParam {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        generation: u64,
        path: String,
        value: f32,
    },
    SetPluckParam {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        generation: u64,
        path: String,
        value: f32,
    },
    SetDrumParam {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        voice: u8,
        generation: u64,
        path: String,
        value: f32,
    },
    SetSampleBankParam {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        generation: u64,
        path: String,
        value: f32,
    },
    SetVibratoParam {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        generation: u64,
        path: String,
        value: f32,
    },
    SetGlideUnisonParam {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        generation: u64,
        path: String,
        value: f32,
    },
    SetFxBusParam {
        #[serde(rename = "busIndex")]
        bus_index: usize,
        #[serde(rename = "slotIndex")]
        slot_index: usize,
        generation: u64,
        param: FxParamId,
        value: f32,
    },
    SetFxBusSlot {
        #[serde(rename = "busIndex")]
        bus_index: usize,
        #[serde(rename = "slotIndex")]
        slot_index: usize,
        generation: u64,
        #[serde(rename = "fxType")]
        fx_type: String,
        #[serde(default)]
        params: BTreeMap<String, Value>,
    },
    SetGlobalFxSlot {
        #[serde(rename = "slotIndex")]
        slot_index: usize,
        generation: u64,
        #[serde(rename = "fxType")]
        fx_type: String,
        #[serde(default)]
        params: BTreeMap<String, Value>,
    },
    SetGlobalFxParam {
        #[serde(rename = "slotIndex")]
        slot_index: usize,
        generation: u64,
        param: FxParamId,
        value: f32,
    },
    MomentaryFxStart {
        id: String,
        epoch: u64,
        #[serde(rename = "fxType")]
        fx_type: String,
        #[serde(default)]
        params: BTreeMap<String, Value>,
        target: RuntimeMomentaryFxTarget,
    },
    MomentaryFxUpdate {
        id: String,
        epoch: u64,
        #[serde(default)]
        params: BTreeMap<String, Value>,
    },
    MomentaryFxStop {
        id: String,
        epoch: u64,
    },
    SamplePreview {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        #[serde(rename = "sampleSlot")]
        sample_slot: usize,
        path: String,
        velocity: u8,
    },
}
