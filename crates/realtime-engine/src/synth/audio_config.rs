use super::param_path_validation::validate_fx_type;
use super::types::{
    default_synth_config, DrumConfig, FmConfig, FxBusConfig, FxBusSlotConfig,
    InstrumentMixerConfig, InstrumentSlotConfig, InstrumentsConfig, MasterFxConfig, MixerConfig,
    MixerRoute, PluckConfig, SynthConfig, VoiceStealingMode, DEFAULT_PAN_POSITIONS,
    INSTRUMENT_SLOT_COUNT,
};
pub use sample_payload::NormalizedSampleConfig;
use sample_payload::{normalize_sample, AudioSamplePayload};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct NormalizedAudioConfig {
    pub instruments: Vec<NormalizedInstrumentSlot>,
    pub mixer: Option<MixerConfig>,
    pub pan_positions: usize,
    pub master_volume: f32,
    pub voice_stealing_mode: Option<VoiceStealingMode>,
    /// The runtime's count of patch loads; a new one makes CPU Guard forget what it learned.
    pub patch_load: u64,
    /// The runtime's miss epoch; a new one counts the engine's misses from 0.
    pub miss_epoch: u64,
}

#[derive(Clone, Debug)]
pub struct NormalizedInstrumentSlot {
    pub kind: String,
    pub slot: InstrumentSlotConfig,
    pub sample: Option<NormalizedSampleConfig>,
}

impl NormalizedAudioConfig {
    pub fn instruments_config(&self) -> InstrumentsConfig {
        InstrumentsConfig {
            instruments: self
                .instruments
                .iter()
                .map(|instrument| instrument.slot.clone())
                .collect(),
            mixer: self.mixer.clone(),
            pan_positions: self.pan_positions,
            master_volume: self.master_volume,
        }
    }

    pub fn sample_bank_signature(&self) -> String {
        self.instruments
            .iter()
            .take(INSTRUMENT_SLOT_COUNT)
            .map(|instrument| {
                let Some(sample) = instrument.active_sample() else {
                    return "-".to_string();
                };
                let paths = sample
                    .slots
                    .iter()
                    .map(|path| path.as_deref().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join("|");
                format!(
                    "{paths}|t={}|g={}|v={}|fc={}|fr={}|s={:?}|p={:?}",
                    sample.tune_semis,
                    sample.gain_pct,
                    sample.velocity_sensitivity_pct,
                    sample.filter_cutoff_hz,
                    sample.filter_resonance,
                    sample.shape,
                    sample.slot_playback
                )
            })
            .collect::<Vec<_>>()
            .join(";")
    }
}

impl NormalizedInstrumentSlot {
    pub fn active_sample(&self) -> Option<&NormalizedSampleConfig> {
        (self.kind == "sampler")
            .then_some(self.sample.as_ref())
            .flatten()
    }
}

#[derive(Deserialize)]
struct AudioConfigPayload {
    instruments: Vec<AudioInstrumentPayload>,
    #[serde(default)]
    mixer: Option<AudioMixerPayload>,
    #[serde(default, rename = "panPositions")]
    pan_positions: Option<usize>,
    #[serde(default, rename = "masterVolume")]
    master_volume: Option<f32>,
    #[serde(default, rename = "voiceStealingMode")]
    voice_stealing_mode: Option<String>,
    #[serde(default, rename = "patchLoad")]
    patch_load: u64,
    #[serde(default, rename = "missEpoch")]
    miss_epoch: u64,
}

#[derive(Clone, Deserialize)]
struct AudioInstrumentPayload {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default, rename = "noteBehavior")]
    note_behavior: Option<String>,
    #[serde(default)]
    synth: Option<SynthConfig>,
    #[serde(default)]
    fm: Option<FmConfig>,
    #[serde(default)]
    pluck: Option<PluckConfig>,
    #[serde(default)]
    drum: Option<DrumConfig>,
    #[serde(default)]
    mixer: Option<AudioInstrumentMixerPayload>,
    #[serde(default)]
    sample: Option<AudioSamplePayload>,
    #[serde(default)]
    vibrato: super::vibrato::VibratoConfig,
    #[serde(flatten)]
    voicing: super::voicing_config::VoicingConfig,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioInstrumentMixerPayload {
    #[serde(default)]
    route: Option<MixerRoute>,
    #[serde(rename = "pan")]
    pan_pos: usize,
    #[serde(default)]
    volume: Option<f32>,
}

#[derive(Deserialize)]
struct AudioMixerPayload {
    #[serde(default)]
    buses: Vec<AudioBusPayload>,
    #[serde(default)]
    master: Option<AudioMasterPayload>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioBusPayload {
    #[serde(default)]
    slot1: Option<Value>,
    #[serde(default)]
    slot2: Option<Value>,
    #[serde(default)]
    slot3: Option<Value>,
    #[serde(rename = "pan")]
    pan_pos: usize,
    #[serde(default)]
    volume_pct: Option<f32>,
}

#[derive(Deserialize)]
struct AudioMasterPayload {
    #[serde(default)]
    slots: Vec<Value>,
}

pub fn normalize_audio_config(config: &Value) -> Result<NormalizedAudioConfig, String> {
    let config = serde_json::from_value::<AudioConfigPayload>(config.clone())
        .map_err(|error| format!("invalid audio config payload: {error}"))?;
    let mixer = config.mixer.map(normalize_mixer).transpose()?;
    let instruments = config
        .instruments
        .into_iter()
        .enumerate()
        .map(|(index, slot)| {
            normalize_instrument_slot(slot)
                .map_err(|error| format!("invalid instrument {}: {error}", index + 1))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(NormalizedAudioConfig {
        instruments,
        mixer,
        pan_positions: config.pan_positions.unwrap_or(DEFAULT_PAN_POSITIONS),
        master_volume: config.master_volume.unwrap_or(100.0),
        voice_stealing_mode: config
            .voice_stealing_mode
            .as_deref()
            .map(|value| {
                VoiceStealingMode::from_wire_name(value)
                    .ok_or_else(|| format!("unknown voice stealing mode `{value}`"))
            })
            .transpose()?,
        patch_load: config.patch_load,
        miss_epoch: config.miss_epoch,
    })
}

pub fn normalize_instrument_slot_config(
    config: &Value,
) -> Result<NormalizedInstrumentSlot, String> {
    let slot = serde_json::from_value::<AudioInstrumentPayload>(config.clone())
        .map_err(|error| format!("invalid instrument slot payload: {error}"))?;
    normalize_instrument_slot(slot)
}

pub fn normalize_fx_slot(value: &Value) -> Result<FxBusSlotConfig, String> {
    match value {
        Value::String(kind) => {
            validate_fx_type(kind)?;
            Ok(FxBusSlotConfig::Kind(kind.clone()))
        }
        Value::Object(object) => {
            let kind = object
                .get("type")
                .and_then(Value::as_str)
                .ok_or_else(|| "expected slot object with string type".to_string())?;
            validate_fx_type(kind)?;
            let params = object
                .get("params")
                .cloned()
                .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
            let params = serde_json::from_value::<BTreeMap<String, Value>>(params)
                .map_err(|error| format!("invalid slot params: {error}"))?;
            Ok(FxBusSlotConfig::Config {
                kind: kind.to_string(),
                params,
            })
        }
        _ => Err("expected slot string or object".to_string()),
    }
}

fn normalize_instrument_slot(
    slot: AudioInstrumentPayload,
) -> Result<NormalizedInstrumentSlot, String> {
    let AudioInstrumentPayload {
        kind,
        note_behavior,
        synth,
        fm,
        pluck,
        drum,
        mixer,
        sample,
        vibrato,
        voicing,
    } = slot;
    if !matches!(
        kind.as_str(),
        "none" | "synth" | "fm" | "pluck" | "drum" | "sampler" | "midi" | "midi_drum"
    ) {
        return Err(format!("unsupported instrument type `{kind}`"));
    }
    if let Some(fm) = fm.as_ref() {
        validate_fm_config(fm)?;
    }
    if let Some(pluck) = pluck.as_ref() {
        pluck.validate()?;
    }
    if let Some(drum) = drum.as_ref() {
        drum.validate()?;
    }
    let normalized_sample = sample
        .map(|sample| normalize_sample(sample, note_behavior.as_deref() == Some("hold")))
        .transpose()?;
    Ok(NormalizedInstrumentSlot {
        slot: InstrumentSlotConfig {
            kind: kind.clone(),
            synth: synth.unwrap_or_else(default_synth_config),
            fm,
            pluck,
            drum,
            mixer: Some(InstrumentMixerConfig {
                route: mixer
                    .as_ref()
                    .and_then(|mixer| mixer.route)
                    .unwrap_or_default(),
                pan_pos: mixer.as_ref().map_or(16, |mixer| mixer.pan_pos),
                volume: mixer
                    .as_ref()
                    .and_then(|mixer| mixer.volume)
                    .unwrap_or(100.0),
            }),
            vibrato: vibrato.clamped(),
            voicing: voicing.clamped(),
        },
        kind,
        sample: normalized_sample,
    })
}

fn validate_fm_config(fm: &FmConfig) -> Result<(), String> {
    let values = [
        fm.amp.gain_pct,
        fm.amp.velocity_sensitivity_pct,
        fm.amp_env.attack_ms,
        fm.amp_env.decay_ms,
        fm.amp_env.sustain_pct,
        fm.amp_env.release_ms,
        fm.index_env.attack_ms,
        fm.index_env.decay_ms,
        fm.index_env.sustain_pct,
        fm.index_env.release_ms,
        fm.filter.cutoff_hz,
        fm.filter.resonance,
        fm.filter.env_amount_pct,
        fm.filter.key_tracking_pct,
        fm.filter_env.attack_ms,
        fm.filter_env.decay_ms,
        fm.filter_env.sustain_pct,
        fm.filter_env.release_ms,
    ];
    let percentages = [fm.velocity_to_index_pct, fm.mod_shape_pct, fm.mod_mix_pct];
    if fm.index > 100
        || fm.ratio_fine_cents.unsigned_abs() > 100
        || percentages.iter().any(|value| *value > 100)
        || values.iter().any(|value| !value.is_finite())
    {
        return Err("invalid FM parameter value".into());
    }
    Ok(())
}

fn normalize_mixer(config: AudioMixerPayload) -> Result<MixerConfig, String> {
    let buses = config
        .buses
        .into_iter()
        .enumerate()
        .map(|(bus_index, bus)| {
            let slots = [bus.slot1, bus.slot2, bus.slot3]
                .into_iter()
                .enumerate()
                .map(|(slot_index, slot)| {
                    slot.map(|value| {
                        normalize_fx_slot(&value).map_err(|error| {
                            format!(
                                "invalid mixer bus {} slot {}: {error}",
                                bus_index + 1,
                                slot_index + 1
                            )
                        })
                    })
                    .transpose()
                    .map(|slot| slot.unwrap_or_else(|| FxBusSlotConfig::Kind("none".into())))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(FxBusConfig {
                slots,
                pan_pos: bus.pan_pos,
                volume_pct: bus.volume_pct.unwrap_or(100.0),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let master = config
        .master
        .map(|master| {
            master
                .slots
                .into_iter()
                .take(2)
                .enumerate()
                .map(|(slot_index, slot)| {
                    normalize_fx_slot(&slot)
                        .map_err(|error| format!("invalid master slot {}: {error}", slot_index + 1))
                })
                .collect::<Result<Vec<_>, _>>()
                .map(|slots| MasterFxConfig { slots })
        })
        .transpose()?;
    Ok(MixerConfig { buses, master })
}

mod sample_payload;
#[cfg(test)]
mod tests;
