use super::results::AudioPrepError;
use super::sample_banks::sample_banks;
use super::{AudioPrepHost, AudioPrepShared, FullConfigRequest};
use realtime_engine::synth::{
    normalize_audio_config, prepare_audio_config, EngineEvent, DEFAULT_AUDIO_SAMPLE_RATE,
};
use std::sync::atomic::Ordering;

pub(super) struct PreparedAudioConfig {
    event: EngineEvent,
    sample_signature: Option<String>,
    pub(super) missing_samples: Vec<String>,
}

pub(super) fn prepare_full_config<H: AudioPrepHost>(
    host: &H,
    shared: &AudioPrepShared<H::SampleRoot>,
    request: &FullConfigRequest<H::SampleRoot>,
) -> Result<PreparedAudioConfig, AudioPrepError> {
    let parsed = normalize_audio_config(&request.config).map_err(AudioPrepError::InvalidConfig)?;
    let next_signature = parsed.sample_bank_signature();
    let should_update_sample_banks = {
        let current = shared
            .sample_bank_signature
            .lock()
            .map_err(|_| AudioPrepError::Failed("sample bank signature lock failed".into()))?;
        *current != next_signature
    };
    ensure_current_audio_revision(
        shared.config_revision.load(Ordering::Acquire),
        request.revision,
    )?;
    let mut missing_samples = Vec::new();
    let sample_banks = should_update_sample_banks
        .then(|| sample_banks(&parsed, &request.samples, host, &mut missing_samples));
    ensure_current_audio_revision(
        shared.config_revision.load(Ordering::Acquire),
        request.revision,
    )?;
    Ok(PreparedAudioConfig {
        event: EngineEvent::SetPreparedAudioConfig {
            generation: request.generation,
            config: prepare_audio_config(
                parsed.instruments_config(),
                sample_banks,
                parsed.voice_stealing_mode,
                DEFAULT_AUDIO_SAMPLE_RATE,
            )
            .for_patch_load(parsed.patch_load)
            .for_miss_epoch(parsed.miss_epoch),
        },
        sample_signature: should_update_sample_banks.then_some(next_signature),
        missing_samples,
    })
}

pub(super) fn ensure_current_audio_revision(
    current: u64,
    expected: u64,
) -> Result<(), AudioPrepError> {
    (current == expected)
        .then_some(())
        .ok_or(AudioPrepError::Superseded)
}

/// Sends the prepared config, then records its sample signature and raises every owner's
/// generation to it.
pub(super) fn apply_prepared_audio_config<H: AudioPrepHost>(
    host: &H,
    shared: &AudioPrepShared<H::SampleRoot>,
    prepared: PreparedAudioConfig,
    generation: u64,
) -> Result<(), String> {
    host.send_prepared(prepared.event)
        .map_err(|error| error.facts.message.unwrap_or_default())?;
    if let Some(signature) = prepared.sample_signature {
        let mut current = shared
            .sample_bank_signature
            .lock()
            .map_err(|_| "sample bank signature lock failed".to_string())?;
        *current = signature;
    }
    let mut generations = shared
        .generations
        .lock()
        .map_err(|_| "audio generation state lock failed".to_string())?;
    generations.full = generations.full.max(generation);
    let full_generation = generations.full;
    for current in &mut generations.instrument {
        *current = (*current).max(full_generation);
    }
    for current in &mut generations.sample {
        *current = (*current).max(full_generation);
    }
    Ok(())
}
