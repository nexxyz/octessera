use crate::audio::AudioService;
use playback_runtime::sample_sandbox::{
    contained_sample_file, sample_relative_path, sample_root_relative,
};
use playback_runtime::SampleLoadError;
use realtime_engine::synth::{
    normalize_audio_config, normalize_instrument_slot_config, NormalizedAudioConfig,
    NormalizedInstrumentSlot, SampleBankConfig, SampleBuffer, SampleSlotConfig,
    INSTRUMENT_SLOT_COUNT, SAMPLE_SLOTS_PER_INSTRUMENT,
};
use rodio_engine_source::EngineEvent;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod audio_config_parse_tests;

pub(crate) fn parse_audio_config(
    config: &serde_json::Value,
) -> Result<NormalizedAudioConfig, String> {
    normalize_audio_config(config)
}

pub(crate) fn parse_normalized_instrument_slot_config(
    config: &serde_json::Value,
) -> Result<NormalizedInstrumentSlot, String> {
    normalize_instrument_slot_config(config)
}

pub(crate) fn sample_banks(
    config: &NormalizedAudioConfig,
    samples_dir: &Path,
    audio: &AudioService,
    missing: &mut Vec<String>,
) -> Vec<SampleBankConfig> {
    config
        .instruments
        .iter()
        .take(INSTRUMENT_SLOT_COUNT)
        .map(|instrument| {
            sample_bank_for_instrument(instrument, samples_dir, audio, missing).unwrap_or_default()
        })
        .collect()
}

pub(crate) fn sample_bank_for_instrument(
    instrument: &NormalizedInstrumentSlot,
    samples_dir: &Path,
    audio: &AudioService,
    missing: &mut Vec<String>,
) -> Option<SampleBankConfig> {
    let sample = instrument.active_sample()?;
    let mut slots = vec![SampleSlotConfig::default(); SAMPLE_SLOTS_PER_INSTRUMENT];
    for (index, path) in sample.slots.iter().enumerate() {
        let Some(path) = path.as_deref() else {
            continue;
        };
        let buffer = resolve_sample_path(samples_dir, path)
            .and_then(|resolved| cached_sample_buffer(audio, &resolved, path).ok());
        if buffer.is_none() {
            missing.push(path.into());
        }
        slots[index].buffer = buffer;
    }
    Some(sample.bank(slots))
}

pub(crate) fn sample_signature(config: &NormalizedAudioConfig) -> String {
    config.sample_bank_signature()
}

pub(crate) fn prepare_sample_preview(
    audio: &AudioService,
    instrument_slot: usize,
    path: &str,
    velocity: u8,
    samples_dir: &Path,
    generation: u64,
) -> Result<EngineEvent, SampleLoadError> {
    let resolved = resolve_sample_path(samples_dir, path)
        .ok_or_else(|| SampleLoadError::Unresolved(path.into()))?;
    let buffer = cached_sample_buffer(audio, &resolved, path)?;
    Ok(EngineEvent::PreviewSample {
        instrument_slot: instrument_slot.min(INSTRUMENT_SLOT_COUNT - 1) as u8,
        generation,
        buffer,
        velocity,
    })
}

pub(crate) fn resolve_sample_path(samples_dir: &Path, path: &str) -> Option<PathBuf> {
    let relative = sample_relative_path(path).ok()?;
    contained_sample_file(samples_dir, sample_root_relative(&relative))
}

fn cached_sample_buffer(
    audio: &AudioService,
    path: &Path,
    display_path: &str,
) -> Result<SampleBuffer, SampleLoadError> {
    match audio.sample_cache.load(path) {
        Ok(Some(buffer)) => Ok(buffer),
        Ok(None) if rodio_engine_source::sample_too_long(path) => {
            Err(SampleLoadError::TooLong(display_path.into()))
        }
        Ok(None) | Err(_) => Err(SampleLoadError::Undecodable(display_path.into())),
    }
}
