use super::results::{
    audio_queue_failure, index_u8, owner_failure, prep_error_message, send_audio_prep_result,
    send_loaded_samples, send_missing_samples, AudioPrepError,
};
use super::sample_banks::sample_bank_for_instrument;
use super::{AudioPrepHost, AudioPrepShared, OwnerRequest};
use crate::{HostMessage, RuntimeStoreResult};
use realtime_engine::synth::{
    normalize_instrument_slot_config, prepare_fx_bus_slot, prepare_global_fx_slot,
    prepare_instrument_slot_config, validate_fx_type, EngineEvent, DEFAULT_AUDIO_SAMPLE_RATE,
};
use serde_json::Value;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;

struct OwnerPrepared {
    event: EngineEvent,
    missing_samples: Vec<String>,
    loaded_samples: Vec<String>,
}

impl<R> OwnerRequest<R> {
    pub(super) fn sequence(&self) -> u64 {
        match self {
            Self::Instrument { sequence, .. }
            | Self::FxBus { sequence, .. }
            | Self::GlobalFx { sequence, .. } => *sequence,
        }
    }
}

/// Prepares and sends one owner replacement, unless a full config queued after it has already
/// superseded it.
pub(super) fn process_owner_request<H: AudioPrepHost>(
    host: &H,
    shared: &AudioPrepShared<H::SampleRoot>,
    request: OwnerRequest<H::SampleRoot>,
    result_tx: &Sender<HostMessage>,
) {
    let sequence = request.sequence();
    let superseded = || shared.latest_full_sequence.load(Ordering::Acquire) > sequence;
    if superseded() {
        return;
    }
    let instrument_commit = match &request {
        OwnerRequest::Instrument {
            instrument_slot,
            generation,
            ..
        } => Some((*instrument_slot, *generation)),
        OwnerRequest::FxBus { .. } | OwnerRequest::GlobalFx { .. } => None,
    };
    let prepared = match prepare_owner(host, request) {
        Ok(prepared) => prepared,
        Err(error) => {
            send_audio_prep_result(result_tx, owner_failure(prep_error_message(error)));
            return;
        }
    };
    if superseded() {
        return;
    }
    let sample_owner = matches!(
        &prepared.event,
        EngineEvent::SetPreparedInstrumentOwner {
            sample_bank: Some(_),
            ..
        }
    );
    if let Err(error) = host.send_prepared(prepared.event) {
        send_audio_prep_result(
            result_tx,
            RuntimeStoreResult::RuntimeFailure { error: error.facts },
        );
        return;
    }
    let Some((instrument_slot, generation)) = instrument_commit else {
        return;
    };
    match commit_instrument_generation(shared, instrument_slot, generation, sample_owner) {
        Err(error) => send_audio_prep_result(result_tx, audio_queue_failure(error)),
        Ok(()) => {
            send_missing_samples(result_tx, Some(instrument_slot), prepared.missing_samples);
            send_loaded_samples(result_tx, instrument_slot, prepared.loaded_samples);
        }
    }
}

fn prepare_owner<H: AudioPrepHost>(
    host: &H,
    request: OwnerRequest<H::SampleRoot>,
) -> Result<OwnerPrepared, AudioPrepError> {
    let event = match request {
        OwnerRequest::Instrument {
            instrument_slot,
            generation,
            config,
            samples,
            ..
        } => return prepare_instrument(host, instrument_slot, generation, &config, &samples),
        OwnerRequest::FxBus {
            bus_index,
            slot_index,
            generation,
            fx_type,
            params,
            ..
        } => {
            checked_fx_type(&fx_type)?;
            EngineEvent::SetPreparedFxBusSlot {
                bus_index: index_u8(bus_index),
                slot_index: index_u8(slot_index),
                generation,
                config: prepare_fx_bus_slot(fx_type, params, DEFAULT_AUDIO_SAMPLE_RATE),
            }
        }
        OwnerRequest::GlobalFx {
            slot_index,
            generation,
            fx_type,
            params,
            ..
        } => {
            checked_fx_type(&fx_type)?;
            EngineEvent::SetPreparedGlobalFxSlot {
                slot_index: index_u8(slot_index),
                generation,
                config: prepare_global_fx_slot(fx_type, params),
            }
        }
    };
    Ok(OwnerPrepared {
        event,
        missing_samples: Vec::new(),
        loaded_samples: Vec::new(),
    })
}

fn checked_fx_type(fx_type: &str) -> Result<(), AudioPrepError> {
    validate_fx_type(fx_type)
        .map(|_| ())
        .map_err(|error| AudioPrepError::InvalidConfig(error.to_string()))
}

fn prepare_instrument<H: AudioPrepHost>(
    host: &H,
    instrument_slot: usize,
    generation: u64,
    config: &Value,
    samples: &H::SampleRoot,
) -> Result<OwnerPrepared, AudioPrepError> {
    let normalized =
        normalize_instrument_slot_config(config).map_err(AudioPrepError::InvalidConfig)?;
    let mut missing_samples = Vec::new();
    let sample_bank = sample_bank_for_instrument(&normalized, samples, host, &mut missing_samples);
    let loaded_samples = normalized
        .active_sample()
        .zip(sample_bank.as_ref())
        .map(|(sample, bank)| {
            sample
                .slots
                .iter()
                .zip(&bank.slots)
                .filter(|(_, slot)| slot.buffer.is_some())
                .filter_map(|(path, _)| path.clone())
                .collect()
        })
        .unwrap_or_default();
    Ok(OwnerPrepared {
        event: EngineEvent::SetPreparedInstrumentOwner {
            instrument_slot: index_u8(instrument_slot),
            generation,
            config: prepare_instrument_slot_config(normalized.slot),
            sample_bank,
        },
        missing_samples,
        loaded_samples,
    })
}

/// A sampler owner forgets the full config's sample signature, so the next full config reloads
/// its banks.
fn commit_instrument_generation<R>(
    shared: &AudioPrepShared<R>,
    instrument_slot: usize,
    generation: u64,
    sample_owner: bool,
) -> Result<(), String> {
    if sample_owner {
        shared
            .sample_bank_signature
            .lock()
            .map_err(|_| "sample bank signature lock failed".to_string())?
            .clear();
    }
    let mut generations = shared
        .generations
        .lock()
        .map_err(|_| "audio generation state lock failed".to_string())?;
    if let Some(current) = generations.instrument.get_mut(instrument_slot) {
        *current = (*current).max(generation);
    }
    if sample_owner {
        if let Some(current) = generations.sample.get_mut(instrument_slot) {
            *current = (*current).max(generation);
        }
    }
    Ok(())
}
