use super::{
    RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts, RuntimeOperation, RuntimeStoreResult,
};

/// What an accepted start request answers.
pub fn recording_start_status(already_running: bool) -> RuntimeStoreResult {
    let message = if already_running {
        "Recording is already running"
    } else {
        "Recording started"
    };
    RuntimeStoreResult::RecordingStatus {
        ok: true,
        message: message.into(),
        active: true,
    }
}

/// What a start request answers while the last take is still being saved, whose own status follows.
pub fn recording_still_saving_status() -> RuntimeStoreResult {
    RuntimeStoreResult::RecordingStatus {
        ok: false,
        message: "Last take is saving".into(),
        active: true,
    }
}

/// The finished take's status; `stopped` when Stop or shutdown ended it rather than Max Time.
pub fn finished_recording_status(
    complete: bool,
    size_limited: bool,
    stopped: bool,
) -> RuntimeStoreResult {
    let (ok, message) = match (size_limited, complete, stopped) {
        (true, _, _) => (false, "Max size: cut short"),
        (false, false, _) => {
            eprintln!("recording incomplete: the writer dropped audio (stopped={stopped})");
            (false, "Recording incomplete")
        }
        (false, true, true) => (true, "Recording saved"),
        (false, true, false) => (true, "Max time: saved"),
    };
    RuntimeStoreResult::RecordingStatus {
        ok,
        message: message.into(),
        active: false,
    }
}

/// Starts the message of a take that did not finish before power-off or an app restart.
pub(crate) const RECORDING_LEFT_UNFINISHED: &str = "recording left unfinished: ";

/// How long that popup stays before the power-off or restart goes on.
pub const RECORDING_LEFT_POPUP: std::time::Duration = std::time::Duration::from_secs(3);

/// A take that did not finish before power-off or an app restart, which goes on without it.
pub fn recording_left_unfinished(message: &str) -> RuntimeErrorFacts {
    recording_failure(format!("{RECORDING_LEFT_UNFINISHED}{message}"))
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn recording_status_texts() {
        assert_eq!(
            text(recording_start_status(false)),
            (true, "Recording started".into(), true)
        );
        assert_eq!(
            text(recording_start_status(true)),
            (true, "Recording is already running".into(), true)
        );
        assert_eq!(
            text(recording_still_saving_status()),
            (false, "Last take is saving".into(), true)
        );

        let finished = |complete, size_limited, stopped| {
            text(finished_recording_status(complete, size_limited, stopped))
        };
        let incomplete = (false, "Recording incomplete".to_string(), false);
        let cut_short = (false, "Max size: cut short".to_string(), false);
        assert_eq!(
            finished(true, false, true),
            (true, "Recording saved".into(), false)
        );
        assert_eq!(
            finished(true, false, false),
            (true, "Max time: saved".into(), false)
        );
        assert_eq!(finished(false, false, true), incomplete);
        assert_eq!(finished(false, false, false), incomplete);
        assert_eq!(finished(true, true, false), cut_short);
        assert_eq!(finished(true, true, true), cut_short);
        assert_eq!(finished(false, true, true), cut_short);
    }
}
