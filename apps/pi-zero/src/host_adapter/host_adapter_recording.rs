use super::PiHostAdapter;
use crate::audio_recording::finished_status;
use media_recording::RecordingStartError;
use playback_runtime::{
    recording_failure, recording_start_status, HostMessage, RuntimeAdapterError,
    RuntimePlatformEffect, RuntimePlatformRequest, RuntimeStoreResult,
};

impl PiHostAdapter {
    pub(super) fn stop_recording_for_transition(
        &self,
        _request: &RuntimePlatformRequest,
    ) -> Result<Option<RuntimeStoreResult>, RuntimeAdapterError> {
        let Some(audio) = &self.audio else {
            return Ok(None);
        };
        audio
            .stop_recording_with_outcome()
            .map(|outcome| outcome.map(|outcome| finished_status(&outcome, true)))
            .map_err(recording_finalization_error)
    }

    pub(super) fn handle_recording_effect(
        &self,
        request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        match &request.effect {
            RuntimePlatformEffect::RecordingStartAudio { max_minutes } => start_reply(
                self.audio.as_ref().map_or_else(
                    || Err(recording_unavailable()),
                    |audio| audio.start_recording(*max_minutes),
                ),
                request,
            ),
            RuntimePlatformEffect::RecordingStartAudioOled { max_minutes } => start_reply(
                self.audio.as_ref().map_or_else(
                    || Err(recording_unavailable()),
                    |audio| audio.start_recording_audio_oled_from_latest(*max_minutes),
                ),
                request,
            ),
            RuntimePlatformEffect::RecordingStop => {
                if let Some(audio) = &self.audio {
                    audio
                        .request_recording_stop()
                        .map_err(recording_finalization_error)?;
                }
                Ok(Vec::new())
            }
            _ => Err(RuntimeAdapterError::from(
                "non-recording effect sent to Pi recording adapter",
            )),
        }
    }
}

fn start_reply(
    result: Result<(), RecordingStartError>,
    request: &RuntimePlatformRequest,
) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
    let already_running = match result {
        Ok(()) => false,
        Err(RecordingStartError::AlreadyActive) => true,
        Err(RecordingStartError::Io(error)) => {
            return Err(RuntimeAdapterError::from_facts(
                request.failure_facts(error),
            ));
        }
    };
    Ok(vec![HostMessage::RuntimeResult {
        result: recording_start_status(already_running),
    }])
}

fn recording_unavailable() -> RecordingStartError {
    RecordingStartError::Io("audio recording unavailable".into())
}

fn recording_finalization_error(error: String) -> RuntimeAdapterError {
    RuntimeAdapterError::from_facts(recording_failure(error))
}
