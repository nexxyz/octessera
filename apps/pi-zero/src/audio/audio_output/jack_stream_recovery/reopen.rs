use super::*;

impl JackRecoveryController {
    pub(super) fn try_open(
        &mut self,
        attempts: usize,
        before_open: &mut impl FnMut(),
        load_tx: Option<AudioLoadStatusSender>,
    ) -> JackRecoveryPhase {
        let attempt = attempts + 1;
        if self.health.external_status() == AudioStreamStatus::Terminal {
            return JackRecoveryPhase::Terminal;
        }
        before_open();
        self.health.clear_recoverable_fault();
        let opened = match (self.opener)(
            self.profile,
            self.health.clone(),
            self.mix_taps.clone(),
            load_tx,
            self.mirror_producers.clone(),
        ) {
            Ok(opened) => opened,
            Err(error) => {
                eprintln!("Jack recovery attempt {attempt} failed: {error}");
                if !error.is_waiting() {
                    self.health.mark_terminal();
                    return JackRecoveryPhase::Terminal;
                }
                return self.failed_attempt(attempt);
            }
        };
        JackRecoveryPhase::Stabilizing {
            opened,
            attempts: attempt,
            stable_until: (self.clock)() + JACK_RECOVERY_STABLE_GRACE,
        }
    }
}
