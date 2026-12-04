use crate::{
    HostMessage, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts, RuntimeOperation,
    RuntimeStoreResult,
};
use std::sync::mpsc::Sender;

pub(super) enum AudioPrepError {
    Superseded,
    InvalidConfig(String),
    Failed(String),
}

pub(super) fn prep_error_message(error: AudioPrepError) -> String {
    match error {
        AudioPrepError::Superseded => "audio preparation superseded".into(),
        AudioPrepError::InvalidConfig(error) | AudioPrepError::Failed(error) => error,
    }
}

pub(super) fn index_u8(index: usize) -> u8 {
    u8::try_from(index).unwrap_or(u8::MAX)
}

pub(super) fn send_audio_prep_result(result_tx: &Sender<HostMessage>, result: RuntimeStoreResult) {
    let _ = result_tx.send(HostMessage::RuntimeResult { result });
}

pub(super) fn send_missing_samples(
    result_tx: &Sender<HostMessage>,
    instrument_slot: Option<usize>,
    paths: Vec<String>,
) {
    if !paths.is_empty() {
        send_audio_prep_result(
            result_tx,
            RuntimeStoreResult::SamplesMissing {
                instrument_slot,
                paths,
            },
        );
    }
}

pub(super) fn send_loaded_samples(
    result_tx: &Sender<HostMessage>,
    instrument_slot: usize,
    paths: Vec<String>,
) {
    if !paths.is_empty() {
        send_audio_prep_result(
            result_tx,
            RuntimeStoreResult::SamplesLoaded {
                instrument_slot,
                paths,
            },
        );
    }
}

pub(super) fn audio_prep_success(revision: u64, request_id: Option<String>) -> RuntimeStoreResult {
    RuntimeStoreResult::OperationSucceeded {
        operation: RuntimeOperation::AudioCommand,
        request_id: None,
        revision: Some(revision),
    }
    .with_optional_identity(request_id, Some(revision))
}

pub(super) fn audio_prep_failure(
    revision: u64,
    request_id: Option<String>,
    message: String,
) -> RuntimeStoreResult {
    audio_failure(RuntimeErrorCode::OperationFailed, message)
        .with_optional_identity(request_id, Some(revision))
}

pub(super) fn audio_config_failure(
    revision: u64,
    request_id: Option<String>,
    message: String,
) -> RuntimeStoreResult {
    owner_failure(message).with_optional_identity(request_id, Some(revision))
}

pub(super) fn owner_failure(message: String) -> RuntimeStoreResult {
    audio_failure(RuntimeErrorCode::InvalidPayload, message)
}

pub(super) fn audio_queue_failure(message: String) -> RuntimeStoreResult {
    audio_failure(RuntimeErrorCode::OperationFailed, message)
}

pub(super) fn sample_preview_failure(
    code: RuntimeErrorCode,
    message: String,
) -> RuntimeStoreResult {
    RuntimeStoreResult::RuntimeFailure {
        error: RuntimeErrorFacts::new(
            RuntimeErrorDomain::Sample,
            code,
            RuntimeOperation::SamplePreview,
            Some(message),
        ),
    }
}

fn audio_failure(code: RuntimeErrorCode, message: String) -> RuntimeStoreResult {
    RuntimeStoreResult::RuntimeFailure {
        error: RuntimeErrorFacts::new(
            RuntimeErrorDomain::Audio,
            code,
            RuntimeOperation::AudioCommand,
            Some(message),
        ),
    }
}
