use crate::recording::DesktopRecording;
use media_recording::{RecordingOutcome, RecordingStartError, RecordingStatus};
use playback_runtime::{
    finished_recording_status, recording_failure, recording_start_status,
    recording_still_saving_status, PlaybackRuntime, RuntimeAdapterError, RuntimePlatformEffect,
    RuntimePlatformRequest, RuntimeStoreResult,
};

pub(crate) fn handle_effect(
    recording: &DesktopRecording,
    request: &RuntimePlatformRequest,
) -> Result<Option<RuntimeStoreResult>, RuntimeAdapterError> {
    match &request.effect {
        RuntimePlatformEffect::RecordingStartAudio { max_minutes } => {
            start_result(recording.start_audio(*max_minutes), request)
        }
        RuntimePlatformEffect::RecordingStartAudioOled { max_minutes } => {
            start_result(recording.start_audio_oled(*max_minutes), request)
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

/// The finished take's status; an `Err` is one that did not finish.
pub(crate) fn finalize_for_shutdown(
    recording: &DesktopRecording,
) -> Result<Option<RuntimeStoreResult>, String> {
    recording
        .stop_audio()
        .map(|outcome| outcome.map(|outcome| finished_status(&outcome, true)))
}

fn start_result(
    result: Result<(), RecordingStartError>,
    request: &RuntimePlatformRequest,
) -> Result<Option<RuntimeStoreResult>, RuntimeAdapterError> {
    match result {
        Ok(()) => Ok(Some(recording_start_status(false))),
        Err(RecordingStartError::AlreadyActive) => Ok(Some(recording_start_status(true))),
        Err(RecordingStartError::StillSaving) => Ok(Some(recording_still_saving_status())),
        Err(RecordingStartError::Io(error)) => Err(RuntimeAdapterError::from_facts(
            request.failure_facts(error),
        )),
    }
}

fn finished_status(outcome: &RecordingOutcome, stopped: bool) -> RuntimeStoreResult {
    finished_recording_status(
        outcome.status == RecordingStatus::Complete,
        outcome.size_limited,
        stopped,
    )
}

pub(crate) fn poll_status(recording: &DesktopRecording) -> Option<RuntimeStoreResult> {
    match recording.poll_completion() {
        Ok(Some((outcome, stopped))) => Some(finished_status(&outcome, stopped)),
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
