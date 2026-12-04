use super::results::{sample_preview_failure, send_audio_prep_result};
use super::{AudioPrepHost, AudioPrepShared, PreviewRequest};
use crate::{HostMessage, RuntimeErrorCode, RuntimeStoreResult, SampleLoadError};
use realtime_engine::synth::{EngineEvent, INSTRUMENT_SLOT_COUNT};
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;

/// Prepares and sends a preview while it is still the latest one asked for and its instrument's
/// sample owner has not changed; a preview overtaken on the way ends silently.
pub(super) fn process_preview<H: AudioPrepHost>(
    host: &H,
    shared: &AudioPrepShared<H::SampleRoot>,
    request: PreviewRequest<H::SampleRoot>,
    result_tx: &Sender<HostMessage>,
) {
    let PreviewRequest {
        instrument_slot,
        path,
        velocity,
        samples,
        preview_token,
        ..
    } = request;
    if shared.preview_generation.load(Ordering::Acquire) != preview_token {
        return;
    }
    let operation_failed =
        |message| sample_preview_failure(RuntimeErrorCode::OperationFailed, message);
    let sample_generation = match shared.sample_owner_generation(instrument_slot) {
        Ok(generation) => generation,
        Err(error) => {
            send_audio_prep_result(result_tx, operation_failed(error));
            return;
        }
    };
    let prepared = prepare_sample_preview(
        host,
        instrument_slot,
        &path,
        velocity,
        &samples,
        sample_generation,
    );
    let current = preview_is_current(shared, instrument_slot, preview_token, sample_generation);
    let result = match (prepared, current) {
        (_, Ok(false)) => return,
        (_, Err(error)) => operation_failed(error),
        (Err(error), Ok(true)) => sample_preview_failure(error.code(), error.message()),
        (Ok(event), Ok(true)) => {
            let duration = event.preview_duration().unwrap_or_default();
            match host.send_prepared(event) {
                Ok(()) => RuntimeStoreResult::SamplePreviewStarted {
                    path,
                    duration_ms: duration.as_millis() as u64,
                },
                Err(error) => operation_failed(error.facts.message.unwrap_or_default()),
            }
        }
    };
    send_audio_prep_result(result_tx, result);
}

pub(super) fn prepare_sample_preview<H: AudioPrepHost>(
    host: &H,
    instrument_slot: usize,
    path: &str,
    velocity: u8,
    samples: &H::SampleRoot,
    generation: u64,
) -> Result<EngineEvent, SampleLoadError> {
    let buffer = host.load_sample(samples, path)?;
    Ok(EngineEvent::PreviewSample {
        instrument_slot: instrument_slot.min(INSTRUMENT_SLOT_COUNT - 1) as u8,
        generation,
        buffer,
        velocity,
    })
}

fn preview_is_current<R>(
    shared: &AudioPrepShared<R>,
    instrument_slot: usize,
    preview_token: u64,
    sample_generation: u64,
) -> Result<bool, String> {
    if shared.preview_generation.load(Ordering::Acquire) != preview_token {
        return Ok(false);
    }
    Ok(shared.sample_owner_generation(instrument_slot)? == sample_generation)
}
