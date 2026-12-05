use crate::recording::DesktopRecording;
use media_recording::{
    finished_take_status, recording_failure, shutdown_take_status, start_status,
};
use playback_runtime::{
    PlaybackRuntime, RuntimeAdapterError, RuntimePlatformEffect, RuntimePlatformRequest,
    RuntimeStoreResult,
};

pub(crate) fn handle_effect(
    recording: &DesktopRecording,
    request: &RuntimePlatformRequest,
) -> Result<Option<RuntimeStoreResult>, RuntimeAdapterError> {
    match &request.effect {
        RuntimePlatformEffect::RecordingStartAudio { max_minutes } => {
            start_status(recording.start_audio(*max_minutes), request).map(Some)
        }
        RuntimePlatformEffect::RecordingStartAudioOled { max_minutes } => {
            start_status(recording.start_audio_oled(*max_minutes), request).map(Some)
        }
        RuntimePlatformEffect::RecordingStop => recording
            .request_stop()
            .map(|()| None)
            .map_err(|error| RuntimeAdapterError::from_facts(request.failure_facts(error))),
        _ => Err(RuntimeAdapterError::from(
            "non-recording effect sent to desktop recording adapter",
        )),
    }
}

pub(crate) fn finalize_for_shutdown(
    recording: &DesktopRecording,
    _request: &RuntimePlatformRequest,
) -> Result<Option<RuntimeStoreResult>, RuntimeAdapterError> {
    recording
        .stop_audio()
        .map(|outcome| outcome.map(|outcome| shutdown_take_status(&outcome.status)))
        .map_err(|error| RuntimeAdapterError::from_facts(recording_failure(error)))
}

pub(crate) fn poll_status(recording: &DesktopRecording) -> Option<RuntimeStoreResult> {
    match recording.poll_completion() {
        Ok(Some((outcome, stopped))) => Some(finished_take_status(&outcome, stopped)),
        Ok(None) => None,
        Err(error) => Some(RuntimeStoreResult::RuntimeFailure {
            error: recording_failure(error),
        }),
    }
}

impl super::DesktopPlaybackHostAdapter {
    pub(crate) fn poll_recording_status(&self) -> Option<RuntimeStoreResult> {
        poll_status(&self.audio.recording)
    }

    #[cfg(feature = "headless")]
    pub(crate) fn recording_stop_pending(&self) -> bool {
        self.audio.recording.stop_pending()
    }

    pub(crate) fn submit_recording_frames(&self, playback: &PlaybackRuntime) -> Result<(), String> {
        self.audio
            .recording
            .submit_current_recording_frames(playback)
    }
}
