use playback_runtime::RuntimeStoreResult;
use std::io;
use std::process::{Command, Output};

#[cfg(board_orange)]
mod orange_update_broker;
#[cfg(board_not_orange)]
mod raspberry_update_command;
#[cfg(board_orange)]
pub(super) use orange_update_broker::production_executor;
#[cfg(board_orange)]
use orange_update_broker::update_command;
#[cfg(all(test, board_orange, unix))]
pub(crate) use orange_update_broker::ORANGE_UPDATE_SOCKET;
#[cfg(board_not_orange)]
pub(super) use raspberry_update_command::production_executor;
#[cfg(board_not_orange)]
pub(crate) use raspberry_update_command::update_command;

const MAX_UPDATE_OUTPUT_CHARS: usize = 512;
#[cfg(any(all(test, board_not_orange), all(board_orange, unix)))]
pub(crate) const UPDATE_ACTIONS: [&str; 3] = ["check", "apply", "rollback"];

const APPLY_NO_ANSWER_MESSAGE: &str = "No answer yet, the update may still finish";

pub(super) trait UpdateExecutor: Send + Sync {
    fn output(&self, command: &mut Command) -> io::Result<Output>;
}

pub(super) fn run(action: &str, executor: &dyn UpdateExecutor) -> RuntimeStoreResult {
    let mut command = update_command(action);
    match executor.output(&mut command) {
        Ok(output) => report(
            action,
            output.status.success(),
            &output.stderr,
            &output.stdout,
        ),
        Err(error) if error.kind() == io::ErrorKind::TimedOut => {
            eprintln!("Update {action} got no answer: {error}");
            RuntimeStoreResult::DeviceUpdateStatus {
                ok: false,
                message: if action == "apply" {
                    APPLY_NO_ANSWER_MESSAGE.into()
                } else {
                    format!("No answer yet for update {action}")
                },
            }
        }
        Err(error) => {
            eprintln!("Update {action} failed to run: {error}");
            RuntimeStoreResult::DeviceUpdateStatus {
                ok: false,
                message: fallback_message(
                    action,
                    false,
                    &format!("Update {action} failed: {error}"),
                ),
            }
        }
    }
}

fn report(action: &str, ok: bool, stderr: &[u8], stdout: &[u8]) -> RuntimeStoreResult {
    let message = if ok {
        bounded_sanitized_text(stdout)
    } else {
        eprintln!(
            "Update {action} failed: stderr={:?} stdout={:?}",
            bounded_sanitized_text(stderr).unwrap_or_default(),
            bounded_sanitized_text(stdout).unwrap_or_default()
        );
        first_line(stderr).or_else(|| first_line(stdout))
    }
    .unwrap_or_else(|| fallback_message(action, ok, ""));
    RuntimeStoreResult::DeviceUpdateStatus { ok, message }
}

/// The first non-blank line of helper output: what fits a toast; the journal has the rest.
fn first_line(output: &[u8]) -> Option<String> {
    String::from_utf8_lossy(output)
        .lines()
        .find_map(|line| bounded_sanitized_text(line.as_bytes()))
}

fn fallback_message(action: &str, ok: bool, detail: &str) -> String {
    if !detail.is_empty() {
        if let Some(detail) = bounded_sanitized_text(detail.as_bytes()) {
            return detail;
        }
    }
    if ok && matches!(action, "apply" | "rollback") {
        format!("Update {action} started")
    } else if ok {
        format!("Update {action} completed")
    } else {
        format!("Update {action} failed")
    }
}

fn bounded_sanitized_text(output: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(output)
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .take(MAX_UPDATE_OUTPUT_CHARS)
        .collect::<String>();
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TimedOutExecutor;

    impl UpdateExecutor for TimedOutExecutor {
        fn output(&self, _command: &mut Command) -> io::Result<Output> {
            Err(io::Error::new(io::ErrorKind::TimedOut, "no answer"))
        }
    }

    #[test]
    fn an_update_with_no_answer_says_it_may_still_finish() {
        assert!(matches!(
            run("apply", &TimedOutExecutor),
            RuntimeStoreResult::DeviceUpdateStatus { ok: false, message }
                if message == APPLY_NO_ANSWER_MESSAGE
        ));
    }

    #[test]
    fn a_check_or_rollback_with_no_answer_promises_no_update() {
        assert!(matches!(
            run("check", &TimedOutExecutor),
            RuntimeStoreResult::DeviceUpdateStatus { ok: false, message }
                if message == "No answer yet for update check"
        ));
        assert!(matches!(
            run("rollback", &TimedOutExecutor),
            RuntimeStoreResult::DeviceUpdateStatus { ok: false, message }
                if message == "No answer yet for update rollback"
        ));
    }

    #[test]
    fn failed_update_prefers_sanitized_bounded_stderr() {
        let result = report(
            "apply",
            false,
            format!("helper failed\n{}", "x".repeat(600)).as_bytes(),
            b"stdout fallback",
        );
        let RuntimeStoreResult::DeviceUpdateStatus { ok, message } = result else {
            panic!("expected update status");
        };
        assert!(!ok);
        assert_eq!(message, "helper failed");
        assert!(!message.chars().any(char::is_control));
        assert!(message.chars().count() <= MAX_UPDATE_OUTPUT_CHARS);
    }

    #[test]
    fn failed_update_uses_stdout_when_stderr_is_empty() {
        let result = report("check", false, b" \n\t", b"helper stdout\n");
        assert!(matches!(
            result,
            RuntimeStoreResult::DeviceUpdateStatus { ok: false, message }
                if message == "helper stdout"
        ));
    }

    #[test]
    fn update_status_uses_fallback_when_helper_has_no_output() {
        assert!(matches!(
            report("apply", true, b"", b""),
            RuntimeStoreResult::DeviceUpdateStatus { ok: true, message }
                if message == "Update apply started"
        ));
        assert!(matches!(
            report("check", false, b"", b""),
            RuntimeStoreResult::DeviceUpdateStatus { ok: false, message }
                if message == "Update check failed"
        ));
    }
}
