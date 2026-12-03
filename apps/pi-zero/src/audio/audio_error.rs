use crate::audio_engine_owner::AudioSendError;
use playback_runtime::{RuntimeAdapterError, RuntimeOperation};
use rodio_engine_source::QueueSendError;
use std::sync::mpsc::TrySendError;

pub(crate) fn audio_queue_error(error: AudioSendError) -> RuntimeAdapterError {
    let message = error.to_string();
    match error {
        AudioSendError::Queue(QueueSendError::Full { .. }) => {
            RuntimeAdapterError::audio_queue_full(RuntimeOperation::AudioCommand, message)
        }
        AudioSendError::Queue(QueueSendError::Disconnected { .. }) | AudioSendError::Lock => {
            RuntimeAdapterError::audio_thread_stopped(RuntimeOperation::AudioCommand, message)
        }
    }
}

pub(super) fn prep_queue_error<T>(error: TrySendError<T>, operation: &str) -> RuntimeAdapterError {
    match error {
        TrySendError::Full(_) => RuntimeAdapterError::audio_preparation_queue_full(operation),
        TrySendError::Disconnected(_) => {
            RuntimeAdapterError::audio_preparation_queue_disconnected(operation)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use playback_runtime::RuntimeErrorCode;
    use rodio_engine_source::{QueueKind, QueueSendError};

    #[test]
    fn queue_error_preserves_full_and_disconnected_runtime_codes() {
        let full = audio_queue_error(AudioSendError::Queue(QueueSendError::Full {
            queue: QueueKind::Latest,
        }));
        assert_eq!(full.facts.code, RuntimeErrorCode::OperationFailed);

        let disconnected = audio_queue_error(AudioSendError::Queue(QueueSendError::Disconnected {
            queue: QueueKind::Latest,
        }));
        assert_eq!(disconnected.facts.code, RuntimeErrorCode::AudioThreadFailed);
    }
}
