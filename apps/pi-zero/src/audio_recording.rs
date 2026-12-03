use media_recording::{OledIngress, RecordingSession, RecordingStartError, RecordingStatus};
use playback_runtime::{
    HostMessage, RuntimeAdapterError, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts,
    RuntimeOperation, RuntimePlatformRequest, RuntimeStoreResult,
};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

#[cfg(test)]
use crate::audio::AudioSink;

/// Takes save to the given directories; every writer thread keeps off the audio core.
pub(crate) fn recording_session(
    audio_directory: PathBuf,
    audio_oled_directory: PathBuf,
) -> RecordingSession {
    RecordingSession::new(audio_directory, audio_oled_directory)
        .with_worker_start(pin_writer_off_audio_core)
}

/// Saves Audio and Audio+Video takes a power cut left as `.partial.wav` or `.partial.avi`.
pub(crate) fn spawn_partial_take_repair(dirs: [PathBuf; 2]) {
    media_recording::spawn_partial_take_repair(
        dirs.iter().map(PathBuf::as_path),
        pin_writer_off_audio_core,
    );
}

fn pin_writer_off_audio_core() {
    #[cfg(not(board_host))]
    crate::audio_priority::pin_background_worker_to_dsp_cpus();
}

pub(crate) fn poll_recording_status(
    recorder: &Arc<Mutex<RecordingSession>>,
    mix_taps: &crate::audio::MixTapState,
    recording_oled: &Arc<RwLock<Option<OledIngress>>>,
) -> Option<RuntimeStoreResult> {
    let mut recorder = match recorder.lock() {
        Ok(recorder) => recorder,
        Err(_) => {
            let clear_error = clear_recording_ingress(mix_taps, recording_oled).err();
            return Some(recording_failure(clear_error.map_or_else(
                || "recorder lock poisoned".to_string(),
                |error| format!("recorder lock poisoned; {error}"),
            )));
        }
    };
    let stop_requested = recorder.stop_requested();
    let result = recorder.poll_completed();
    if !matches!(&result, Ok(None)) {
        if let Err(error) = clear_recording_ingress(mix_taps, recording_oled) {
            return Some(recording_failure(error));
        }
    }
    match result {
        Ok(Some(outcome)) if outcome.size_limited => {
            eprintln!(
                "recording cut at the file-size cap: path={} frames={} status={:?}",
                outcome.path.display(),
                outcome.frames_written,
                outcome.status
            );
            Some(size_limit_recording_status())
        }
        Ok(Some(outcome)) if stop_requested => {
            println!(
                "recording stopped: path={} frames={} status={:?}",
                outcome.path.display(),
                outcome.frames_written,
                outcome.status
            );
            Some(recording_status(outcome.status))
        }
        Ok(Some(outcome)) => Some(max_time_recording_status(outcome.status)),
        Ok(None) => None,
        Err(error) => Some(recording_failure(error.to_string())),
    }
}

fn clear_recording_ingress(
    mix_taps: &crate::audio::MixTapState,
    recording_oled: &Arc<RwLock<Option<OledIngress>>>,
) -> Result<(), String> {
    mix_taps
        .write()
        .map_err(|_| "recording tap lock poisoned".to_string())?
        .recording = None;
    *recording_oled
        .write()
        .map_err(|_| "OLED recording lock poisoned".to_string())? = None;
    Ok(())
}

pub(crate) fn recording_status(status: RecordingStatus) -> RuntimeStoreResult {
    recording_status_with_complete_message(status, "Recording saved")
}

pub(crate) fn max_time_recording_status(status: RecordingStatus) -> RuntimeStoreResult {
    recording_status_with_complete_message(status, "Max time: saved")
}

/// The take reached the recording file-size cap before Stop or Max Time and was cut there.
pub(crate) fn size_limit_recording_status() -> RuntimeStoreResult {
    RuntimeStoreResult::RecordingStatus {
        ok: false,
        message: "Max size: cut short".into(),
        active: false,
    }
}

fn recording_status_with_complete_message(
    status: RecordingStatus,
    complete_message: &str,
) -> RuntimeStoreResult {
    match status {
        RecordingStatus::Complete => RuntimeStoreResult::RecordingStatus {
            ok: true,
            message: complete_message.into(),
            active: false,
        },
        RecordingStatus::Incomplete {
            gap_count,
            gap_frames,
            overflow_count,
            overflow_frames,
        } => {
            eprintln!(
                "recording incomplete: gaps={gap_count} gap_frames={gap_frames} overflows={overflow_count} overflow_frames={overflow_frames}"
            );
            RuntimeStoreResult::RecordingStatus {
                ok: false,
                message: "Recording incomplete".into(),
                active: false,
            }
        }
    }
}

pub(crate) fn recording_start_result(
    result: Result<(), RecordingStartError>,
    request: &RuntimePlatformRequest,
) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
    let status = match result {
        Ok(()) => RuntimeStoreResult::RecordingStatus {
            ok: true,
            message: "Recording started".into(),
            active: true,
        },
        Err(RecordingStartError::AlreadyActive) => RuntimeStoreResult::RecordingStatus {
            ok: true,
            message: "Recording is already running".into(),
            active: true,
        },
        Err(RecordingStartError::Io(error)) => {
            return Err(RuntimeAdapterError::from_facts(
                request.failure_facts(error),
            ));
        }
    };
    Ok(vec![HostMessage::RuntimeResult { result: status }])
}

fn recording_failure(message: impl Into<String>) -> RuntimeStoreResult {
    RuntimeStoreResult::RuntimeFailure {
        error: RuntimeErrorFacts::new(
            RuntimeErrorDomain::Recording,
            RuntimeErrorCode::OperationFailed,
            RuntimeOperation::Recording,
            Some(message.into()),
        ),
    }
}

#[cfg(test)]
pub(crate) fn recording_owner(_outputs: playback_runtime::AudioOutputSet) -> Option<AudioSink> {
    Some(AudioSink::Jack)
}

pub(crate) fn recording_finalization_error(error: String) -> playback_runtime::RuntimeAdapterError {
    playback_runtime::RuntimeAdapterError::from_facts(playback_runtime::RuntimeErrorFacts::new(
        playback_runtime::RuntimeErrorDomain::Recording,
        playback_runtime::RuntimeErrorCode::OperationFailed,
        playback_runtime::RuntimeOperation::Recording,
        Some(error),
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn recording_owner_covers_every_non_empty_output_set() {
        use super::recording_owner;
        use crate::audio::AudioSink;
        let cases = [
            ((true, false, false), Some(AudioSink::Jack)),
            ((false, true, false), Some(AudioSink::Jack)),
            ((false, false, true), Some(AudioSink::Jack)),
            ((true, true, false), Some(AudioSink::Jack)),
            ((true, false, true), Some(AudioSink::Jack)),
            ((false, true, true), Some(AudioSink::Jack)),
            ((true, true, true), Some(AudioSink::Jack)),
        ];
        for ((dac, usb, hdmi), owner) in cases {
            let outputs = playback_runtime::AudioOutputSet::from_flags(dac, usb, hdmi).unwrap();
            assert_eq!(recording_owner(outputs), owner);
        }
    }

    #[test]
    fn jack_recording_tap_policy_keeps_single_callback_owner() {
        use super::recording_owner;
        use crate::audio::AudioSink;

        assert_eq!(
            recording_owner(
                playback_runtime::AudioOutputSet::from_flags(false, true, false).unwrap()
            ),
            Some(AudioSink::Jack)
        );
        assert_eq!(
            recording_owner(
                playback_runtime::AudioOutputSet::from_flags(true, true, false).unwrap()
            ),
            Some(AudioSink::Jack)
        );
        assert_eq!(
            recording_owner(playback_runtime::AudioOutputSet::jack()),
            Some(AudioSink::Jack)
        );
    }
}
