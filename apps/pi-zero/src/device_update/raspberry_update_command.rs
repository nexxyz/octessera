use super::UpdateExecutor;
use std::io::{self, BufRead, BufReader};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::Arc;
use std::thread;

struct CommandUpdateExecutor;

impl UpdateExecutor for CommandUpdateExecutor {
    fn output(&self, command: &mut Command) -> io::Result<Output> {
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut reply = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            BufReader::new(stdout).read_until(b'\n', &mut reply)?;
        }
        if reply.ends_with(b"\n") {
            thread::spawn(move || child.wait_with_output());
            return Ok(Output {
                status: ExitStatus::default(),
                stdout: reply,
                stderr: Vec::new(),
            });
        }
        let output = child.wait_with_output()?;
        Ok(Output {
            stdout: reply,
            ..output
        })
    }
}

pub(crate) fn production_executor() -> Arc<dyn UpdateExecutor> {
    Arc::new(CommandUpdateExecutor)
}

pub(super) fn update_command(action: &str) -> Command {
    let mut command = Command::new("sudo");
    command.args(["-n", "/usr/local/sbin/octessera-update", action]);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_command_runs_the_sudo_scoped_helper() {
        let command = update_command("apply");
        assert_eq!(
            command
                .get_args()
                .map(|value| value.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            vec!["-n", "/usr/local/sbin/octessera-update", "apply"]
        );
    }

    fn shell(unix: &str, windows: &str) -> Command {
        let (program, flag, script) = if cfg!(windows) {
            ("cmd", "/C", windows)
        } else {
            ("sh", "-c", unix)
        };
        let mut command = Command::new(program);
        command.args([flag, script]);
        command
    }

    #[test]
    fn the_reply_line_is_reported_before_the_switch_stops_the_updater() {
        let started = std::time::Instant::now();
        let output = CommandUpdateExecutor
            .output(&mut shell(
                "echo 'Going back to v0.9.0; Octessera restarts in a moment'; echo 'sudo: unable to send audit message: Operation not permitted' >&2; sleep 30; exit 143",
                "echo Going back to v0.9.0; Octessera restarts in a moment& echo sudo: unable to send audit message: Operation not permitted 1>&2& ping -n 31 127.0.0.1 >nul& exit 143",
            ))
            .expect("updater output");
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        assert!(matches!(
            super::super::report("rollback", output.status.success(), &output.stderr, &output.stdout),
            playback_runtime::RuntimeStoreResult::DeviceUpdateStatus { ok: true, message }
                if message == "Going back to v0.9.0; Octessera restarts in a moment"
        ));
    }

    #[test]
    fn an_updater_error_without_a_reply_line_keeps_its_exit_status_and_stderr() {
        let mut command = shell(
            "echo 'No previous release to go back to' >&2; exit 1",
            "echo No previous release to go back to 1>&2& exit 1",
        );
        let output = CommandUpdateExecutor
            .output(&mut command)
            .expect("updater output");
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&output.stderr).trim(),
            "No previous release to go back to"
        );
    }
}
