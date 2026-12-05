use crate::{RecordingOutcome, RecordingStartError, RecordingStatus};
use playback_runtime::{
    RuntimeAdapterError, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts, RuntimeOperation,
    RuntimePlatformRequest, RuntimeStoreResult,
};

/// What a start request answers; a file-system failure fails the request.
pub fn start_status(
    result: Result<(), RecordingStartError>,
    request: &RuntimePlatformRequest,
) -> Result<RuntimeStoreResult, RuntimeAdapterError> {
    let message = match result {
        Ok(()) => "Recording started",
        Err(RecordingStartError::AlreadyActive) => "Recording is already running",
        Err(RecordingStartError::Io(error)) => {
            return Err(RuntimeAdapterError::from_facts(
                request.failure_facts(error),
            ))
        }
    };
    Ok(RuntimeStoreResult::RecordingStatus {
        ok: true,
        message: message.into(),
        active: true,
    })
}

/// The finished take's status; `stopped` when Stop ended it rather than Max Time.
pub fn finished_take_status(outcome: &RecordingOutcome, stopped: bool) -> RuntimeStoreResult {
    if outcome.size_limited {
        return RuntimeStoreResult::RecordingStatus {
            ok: false,
            message: "Max size: cut short".into(),
            active: false,
        };
    }
    let complete_message = if stopped {
        "Recording saved"
    } else {
        "Max time: saved"
    };
    take_status(&outcome.status, complete_message)
}

/// The status of a take stopped for shutdown or a power transition.
pub fn shutdown_take_status(status: &RecordingStatus) -> RuntimeStoreResult {
    take_status(status, "Recording saved")
}

/// A recorder failure outside a start request.
pub fn recording_failure(message: String) -> RuntimeErrorFacts {
    RuntimeErrorFacts::new(
        RuntimeErrorDomain::Recording,
        RuntimeErrorCode::OperationFailed,
        RuntimeOperation::Recording,
        Some(message),
    )
}

fn take_status(status: &RecordingStatus, complete_message: &str) -> RuntimeStoreResult {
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

#[cfg(test)]
mod tests {
    use super::*;
    use playback_runtime::RuntimePlatformEffect;
    use std::path::PathBuf;

    fn outcome(status: RecordingStatus, size_limited: bool) -> RecordingOutcome {
        RecordingOutcome {
            path: PathBuf::from("take.wav"),
            frames_written: 1,
            status,
            size_limited,
        }
    }

    fn incomplete() -> RecordingStatus {
        RecordingStatus::Incomplete {
            gap_count: 0,
            gap_frames: 1,
            overflow_count: 0,
            overflow_frames: 2,
        }
    }

    fn text(result: RuntimeStoreResult) -> (bool, String, bool) {
        match result {
            RuntimeStoreResult::RecordingStatus {
                ok,
                message,
                active,
            } => (ok, message, active),
            other => panic!("expected a recording status, got {other:?}"),
        }
    }

    #[test]
    fn every_recording_status_text_matches_the_boards() {
        let request = RuntimePlatformRequest::new(
            RuntimePlatformEffect::RecordingStartAudio { max_minutes: 1 },
            "start".into(),
            None,
        );
        let started = |result| text(start_status(result, &request).unwrap());
        assert_eq!(started(Ok(())), (true, "Recording started".into(), true));
        assert_eq!(
            started(Err(RecordingStartError::AlreadyActive)),
            (true, "Recording is already running".into(), true)
        );
        assert!(start_status(Err(RecordingStartError::Io("disk".into())), &request).is_err());

        let finished = |status, size_limited, stopped| {
            text(finished_take_status(
                &outcome(status, size_limited),
                stopped,
            ))
        };
        let saved = (true, "Recording saved".to_string(), false);
        let incomplete_text = (false, "Recording incomplete".to_string(), false);
        assert_eq!(finished(RecordingStatus::Complete, false, true), saved);
        assert_eq!(
            finished(RecordingStatus::Complete, false, false),
            (true, "Max time: saved".into(), false)
        );
        assert_eq!(finished(incomplete(), false, true), incomplete_text);
        assert_eq!(finished(incomplete(), false, false), incomplete_text);
        for stopped in [true, false] {
            assert_eq!(
                finished(RecordingStatus::Complete, true, stopped),
                (false, "Max size: cut short".into(), false)
            );
        }

        assert_eq!(
            text(shutdown_take_status(&RecordingStatus::Complete)),
            saved
        );
        assert_eq!(text(shutdown_take_status(&incomplete())), incomplete_text);
    }
}
