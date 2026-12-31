use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PowerAction {
    Reboot,
    Shutdown,
    RestartApp,
}

/// Exit status that makes systemd start the app again on both boards: Raspberry
/// restarts always, Orange restarts on failure except status 78.
const APP_RESTART_EXIT_STATUS: u8 = 75;

static APP_RESTART_SUBMITTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn submit_app_restart() {
    APP_RESTART_SUBMITTED.store(true, Ordering::SeqCst);
}

pub(crate) fn process_exit_code() -> std::process::ExitCode {
    if APP_RESTART_SUBMITTED.load(Ordering::SeqCst) {
        std::process::ExitCode::from(APP_RESTART_EXIT_STATUS)
    } else {
        std::process::ExitCode::SUCCESS
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PowerLifecyclePhase {
    RecoverySave,
    Safety,
    PowerSubmit,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PowerLifecycleFailure {
    pub(crate) action: PowerAction,
    pub(crate) phase: PowerLifecyclePhase,
    pub(crate) message: String,
}

impl PowerLifecycleFailure {
    /// Only a failed recovery save leaves everything running; past it the lifecycle has begun to
    /// silence the instrument.
    pub(crate) fn ends_run(&self) -> bool {
        self.phase != PowerLifecyclePhase::RecoverySave
    }
}

impl std::fmt::Display for PowerLifecycleFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "ordinary {:?} failed during {:?}: {}",
            self.action, self.phase, self.message
        )
    }
}

pub(crate) trait PowerLifecycleCallbacks {
    fn save_recovery(&mut self) -> Result<(), String>;
    fn panic_external_midi(&mut self) -> Result<(), String>;
    fn silence_internal_audio(&mut self) -> Result<(), String>;
    fn acknowledge_terminal(&mut self, action: PowerAction) -> Result<(), String>;
    fn submit_power(&mut self, action: PowerAction) -> Result<(), String>;
}

pub(crate) fn run_power_lifecycle(
    action: PowerAction,
    callbacks: &mut impl PowerLifecycleCallbacks,
) -> Result<(), PowerLifecycleFailure> {
    let failed = |phase| {
        move |message| PowerLifecycleFailure {
            action,
            phase,
            message,
        }
    };
    callbacks
        .save_recovery()
        .map_err(failed(PowerLifecyclePhase::RecoverySave))?;
    let panic_error = callbacks.panic_external_midi().err();
    let silence_error = callbacks.silence_internal_audio().err();
    safety_error(panic_error, silence_error)
        .map_or(Ok(()), Err)
        .map_err(failed(PowerLifecyclePhase::Safety))?;
    if let Err(error) = callbacks.acknowledge_terminal(action) {
        eprintln!("pi {action:?} goes on without its last picture: {error}");
    }
    callbacks
        .submit_power(action)
        .map_err(failed(PowerLifecyclePhase::PowerSubmit))
}

fn safety_error(panic_error: Option<String>, silence_error: Option<String>) -> Option<String> {
    match (panic_error, silence_error) {
        (None, None) => None,
        (Some(panic), None) => Some(format!("external MIDI panic failed: {panic}")),
        (None, Some(silence)) => Some(format!("internal audio silence failed: {silence}")),
        (Some(panic), Some(silence)) => Some(format!(
            "external MIDI panic failed: {panic}; internal audio silence failed: {silence}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct TraceCallbacks {
        events: Vec<&'static str>,
        save_error: Option<&'static str>,
        panic_error: Option<&'static str>,
        silence_error: Option<&'static str>,
        terminal_error: Option<&'static str>,
        submit_error: Option<&'static str>,
    }

    impl PowerLifecycleCallbacks for TraceCallbacks {
        fn save_recovery(&mut self) -> Result<(), String> {
            self.events.push("save");
            self.save_error.map_or(Ok(()), |error| Err(error.into()))
        }

        fn panic_external_midi(&mut self) -> Result<(), String> {
            self.events.push("midi-panic");
            self.panic_error.map_or(Ok(()), |error| Err(error.into()))
        }

        fn silence_internal_audio(&mut self) -> Result<(), String> {
            self.events.push("internal-silence");
            self.silence_error.map_or(Ok(()), |error| Err(error.into()))
        }

        fn acknowledge_terminal(&mut self, _action: PowerAction) -> Result<(), String> {
            self.events.push("terminal-ack");
            self.terminal_error
                .map_or(Ok(()), |error| Err(error.into()))
        }

        fn submit_power(&mut self, _action: PowerAction) -> Result<(), String> {
            self.events.push("power-submit");
            self.submit_error.map_or(Ok(()), |error| Err(error.into()))
        }
    }

    #[test]
    fn ordinary_reboot_and_shutdown_have_the_same_order() {
        for action in [
            PowerAction::Reboot,
            PowerAction::Shutdown,
            PowerAction::RestartApp,
        ] {
            let mut callbacks = TraceCallbacks::default();
            assert_eq!(run_power_lifecycle(action, &mut callbacks), Ok(()));
            assert_eq!(
                callbacks.events,
                [
                    "save",
                    "midi-panic",
                    "internal-silence",
                    "terminal-ack",
                    "power-submit"
                ]
            );
        }
    }

    #[test]
    fn a_failed_last_picture_still_sends_the_power_command_once() {
        for action in [
            PowerAction::Reboot,
            PowerAction::Shutdown,
            PowerAction::RestartApp,
        ] {
            let mut callbacks = TraceCallbacks {
                terminal_error: Some("terminal"),
                ..TraceCallbacks::default()
            };
            assert_eq!(run_power_lifecycle(action, &mut callbacks), Ok(()));
            assert_eq!(callbacks.events[3..], ["terminal-ack", "power-submit"]);
        }
    }

    #[test]
    fn safety_attempts_both_operations_when_panic_fails() {
        let mut callbacks = TraceCallbacks {
            panic_error: Some("midi"),
            ..TraceCallbacks::default()
        };
        let failure = run_power_lifecycle(PowerAction::Reboot, &mut callbacks).unwrap_err();
        assert_eq!(failure.phase, PowerLifecyclePhase::Safety);
        assert_eq!(callbacks.events, ["save", "midi-panic", "internal-silence"]);
        assert!(failure.ends_run());
    }

    #[test]
    fn every_failed_phase_prevents_later_phases() {
        for (phase, callbacks) in [
            (
                PowerLifecyclePhase::RecoverySave,
                TraceCallbacks {
                    save_error: Some("save"),
                    ..TraceCallbacks::default()
                },
            ),
            (
                PowerLifecyclePhase::Safety,
                TraceCallbacks {
                    silence_error: Some("silence"),
                    ..TraceCallbacks::default()
                },
            ),
            (
                PowerLifecyclePhase::PowerSubmit,
                TraceCallbacks {
                    submit_error: Some("power"),
                    ..TraceCallbacks::default()
                },
            ),
        ] {
            let mut callbacks = callbacks;
            let failure = run_power_lifecycle(PowerAction::Shutdown, &mut callbacks).unwrap_err();
            assert_eq!(failure.phase, phase);
            match phase {
                PowerLifecyclePhase::RecoverySave => {
                    assert_eq!(callbacks.events, ["save"]);
                    assert!(!failure.ends_run());
                }
                PowerLifecyclePhase::Safety => {
                    assert_eq!(callbacks.events, ["save", "midi-panic", "internal-silence"]);
                    assert!(failure.ends_run());
                }
                PowerLifecyclePhase::PowerSubmit => {
                    assert_eq!(
                        callbacks.events,
                        [
                            "save",
                            "midi-panic",
                            "internal-silence",
                            "terminal-ack",
                            "power-submit"
                        ]
                    );
                    assert!(failure.ends_run());
                }
            }
        }
    }
}
