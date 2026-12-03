use super::audio_output_open::{JackStreamOpener, OpenedAudioSink};
use super::audio_profile::AudioProfile;
use super::MixTapState;
use crate::audio_engine_owner::AudioEngineOwner;
use crate::audio_stream_health::{AudioStreamHealth, AudioStreamStatus};
use rodio_engine_source::{AudioLoadStatusSender, PcmMirrorProducers};
use std::sync::Arc;
use std::time::{Duration, Instant};

const JACK_RECOVERY_RETRY_INTERVAL: Duration = Duration::from_millis(50);
const JACK_RECOVERY_STABLE_GRACE: Duration = Duration::from_millis(250);
pub(super) const JACK_RECOVERY_MAX_ATTEMPTS: usize = 3;

pub(super) type JackRecoveryClock = Arc<dyn Fn() -> Instant + Send + Sync>;

pub(super) fn system_clock() -> JackRecoveryClock {
    Arc::new(Instant::now)
}

enum JackRecoveryPhase {
    Healthy,
    Retrying {
        attempts: usize,
        next_attempt_at: Instant,
    },
    Stabilizing {
        opened: OpenedAudioSink,
        attempts: usize,
        stable_until: Instant,
    },
    Terminal,
}

/// Owns the required Jack stream on both boards: lets go of the playing engine when the stream is
/// lost, reopens it while its health reports a recoverable loss, and settles in Terminal otherwise.
pub(super) struct JackRecoveryController {
    health: AudioStreamHealth,
    current: Option<OpenedAudioSink>,
    phase: JackRecoveryPhase,
    profile: AudioProfile,
    engine: AudioEngineOwner,
    mix_taps: Option<MixTapState>,
    mirror_producers: PcmMirrorProducers,
    opener: JackStreamOpener,
    clock: JackRecoveryClock,
}

pub(super) struct JackRecoveryDependencies {
    pub(super) profile: AudioProfile,
    pub(super) engine: AudioEngineOwner,
    pub(super) mix_taps: Option<MixTapState>,
    pub(super) mirror_producers: PcmMirrorProducers,
    pub(super) opener: JackStreamOpener,
    pub(super) clock: JackRecoveryClock,
}

impl JackRecoveryController {
    /// Takes the opened Jack stream and attaches the engine to it.
    pub(super) fn new(
        initial: OpenedAudioSink,
        dependencies: JackRecoveryDependencies,
    ) -> Result<Self, String> {
        let JackRecoveryDependencies {
            profile,
            engine,
            mix_taps,
            mirror_producers,
            opener,
            clock,
        } = dependencies;
        let engine_tx = initial
            .engine_tx
            .clone()
            .ok_or("Jack engine event sender is missing")?;
        engine.attach(engine_tx)?;
        Ok(Self {
            health: initial.health.clone(),
            current: Some(initial),
            phase: JackRecoveryPhase::Healthy,
            profile,
            engine,
            mix_taps,
            mirror_producers,
            opener,
            clock,
        })
    }

    #[cfg(test)]
    pub(super) fn recover_if_due(&mut self) -> bool {
        self.recover_if_due_with(|| {}, None)
    }

    /// Moves recovery on; true when it let go of the playing engine, whose sound ends there.
    pub(super) fn recover_if_due_with(
        &mut self,
        mut before_open: impl FnMut(),
        load_tx: Option<AudioLoadStatusSender>,
    ) -> bool {
        let now = (self.clock)();
        let phase = std::mem::replace(&mut self.phase, JackRecoveryPhase::Terminal);
        let was_healthy = matches!(phase, JackRecoveryPhase::Healthy);
        self.phase = match phase {
            JackRecoveryPhase::Healthy
                if self.health.external_status() == AudioStreamStatus::Terminal =>
            {
                self.detach_current();
                JackRecoveryPhase::Terminal
            }
            JackRecoveryPhase::Healthy
                if self.health.external_status() == AudioStreamStatus::Recovering =>
            {
                self.detach_current();
                JackRecoveryPhase::Retrying {
                    attempts: 0,
                    next_attempt_at: now,
                }
            }
            JackRecoveryPhase::Healthy => JackRecoveryPhase::Healthy,
            JackRecoveryPhase::Retrying {
                attempts,
                next_attempt_at,
            } if now >= next_attempt_at => self.try_open(attempts, &mut before_open, load_tx),
            JackRecoveryPhase::Retrying {
                attempts,
                next_attempt_at,
            } => JackRecoveryPhase::Retrying {
                attempts,
                next_attempt_at,
            },
            JackRecoveryPhase::Stabilizing {
                opened,
                attempts,
                stable_until,
            } => self.finish_stabilizing(opened, attempts, stable_until, now),
            JackRecoveryPhase::Terminal => JackRecoveryPhase::Terminal,
        };
        was_healthy && !matches!(self.phase, JackRecoveryPhase::Healthy)
    }

    pub(super) fn device_status(&self) -> AudioStreamStatus {
        if matches!(self.phase, JackRecoveryPhase::Terminal) || self.health.external_is_terminal() {
            AudioStreamStatus::Terminal
        } else if matches!(self.phase, JackRecoveryPhase::Healthy)
            && self.health.external_status() == AudioStreamStatus::Healthy
        {
            AudioStreamStatus::Healthy
        } else {
            AudioStreamStatus::Recovering
        }
    }

    pub(super) fn runtime_status(&self) -> AudioStreamStatus {
        if self.health.runtime_status() == AudioStreamStatus::Terminal {
            AudioStreamStatus::Terminal
        } else {
            self.device_status()
        }
    }

    pub(super) fn report_runtime_terminal(&self) {
        self.health.log_worker_terminal_once();
    }

    fn finish_stabilizing(
        &mut self,
        opened: OpenedAudioSink,
        attempts: usize,
        stable_until: Instant,
        now: Instant,
    ) -> JackRecoveryPhase {
        if self.health.external_status() == AudioStreamStatus::Terminal {
            return JackRecoveryPhase::Terminal;
        }
        if self.health.external_status() == AudioStreamStatus::Recovering {
            eprintln!("Jack recovery attempt {attempts} remained unstable");
            drop(opened);
            return self.failed_attempt(attempts);
        }
        if now < stable_until {
            return JackRecoveryPhase::Stabilizing {
                opened,
                attempts,
                stable_until,
            };
        }
        let Some(engine_tx) = opened.engine_tx.as_ref() else {
            self.health.mark_terminal();
            drop(opened);
            return JackRecoveryPhase::Terminal;
        };
        if let Err(error) = self.engine.attach(engine_tx.clone()) {
            eprintln!("Jack recovery replay failed: {error}");
            self.health.mark_terminal();
            drop(opened);
            return JackRecoveryPhase::Terminal;
        }
        self.current = Some(opened);
        JackRecoveryPhase::Healthy
    }

    fn failed_attempt(&self, attempts: usize) -> JackRecoveryPhase {
        if attempts >= JACK_RECOVERY_MAX_ATTEMPTS {
            self.health.mark_terminal();
            eprintln!("Jack recovery reached its terminal state");
            JackRecoveryPhase::Terminal
        } else {
            JackRecoveryPhase::Retrying {
                attempts,
                next_attempt_at: (self.clock)() + JACK_RECOVERY_RETRY_INTERVAL,
            }
        }
    }

    fn detach_current(&mut self) {
        self.engine.detach();
        drop(self.current.take());
    }
}

mod reopen;
