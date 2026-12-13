use playback_runtime::{
    HostMessage, NativeRunner, PlaybackRuntime, RuntimeTransportState, SyncSource,
};
use std::time::{Duration, Instant};

pub(crate) const PLAYBACK_TICK: Duration = Duration::from_millis(8);
pub(crate) const SNAPSHOT_TICK: Duration = Duration::from_millis(33);
pub(crate) const MAINTENANCE_TICK: Duration = Duration::from_millis(50);
pub(crate) const SLEEP_MAX: Duration = Duration::from_millis(8);
/// A MIDI arrival wakes the loop, but one drain takes at most its realtime budget, so under an
/// external clock the loop checks the MIDI channel at least this often; clock-driven output is
/// stamped from each byte's arrival, and this bound keeps a backlog's pickup well inside the
/// sequenced output delay.
const EXTERNAL_CLOCK_SLEEP_MAX: Duration = Duration::from_millis(1);
const SNAPSHOT_RETRY_DELAY: Duration = Duration::from_millis(4);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DisplaySnapshotDue {
    pub(crate) one_shot: bool,
    pub(crate) continuous: bool,
}

impl DisplaySnapshotDue {
    pub(crate) fn any(self) -> bool {
        self.one_shot || self.continuous
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RuntimeAdvance {
    pub(crate) elapsed: Duration,
    pub(crate) lateness: Duration,
    pub(crate) request_snapshot: bool,
}

pub(crate) struct HardwareRuntimeScheduler {
    last_tick_at: Instant,
    last_accepted_snapshot_at: Instant,
    last_snapshot_attempt_at: Instant,
    last_accepted_snapshot_revision: u64,
    presented_snapshot_revision: u64,
    realtime_active: bool,
    snapshot_retry_at: Option<Instant>,
}

impl HardwareRuntimeScheduler {
    pub(crate) fn new(now: Instant, initial_presented_revision: u64) -> Self {
        Self {
            last_tick_at: now,
            last_accepted_snapshot_at: now,
            last_snapshot_attempt_at: now,
            last_accepted_snapshot_revision: initial_presented_revision,
            presented_snapshot_revision: initial_presented_revision,
            realtime_active: false,
            snapshot_retry_at: None,
        }
    }

    pub(crate) fn next_runtime_advance(
        &mut self,
        now: Instant,
        playback: &PlaybackRuntime,
        runner_deadline: Option<Instant>,
    ) -> Option<RuntimeAdvance> {
        self.observe_snapshot(now, playback);
        let realtime_active = runtime_tick_needed(playback, runner_deadline);
        if realtime_active != self.realtime_active {
            self.realtime_active = realtime_active;
            self.last_tick_at = playback
                .clock_origin()
                .filter(|origin| {
                    realtime_active
                        && (self.last_tick_at..=now).contains(origin)
                        && now.duration_since(*origin) <= PLAYBACK_TICK
                })
                .unwrap_or(now);
            return None;
        }

        let interval = if realtime_active {
            PLAYBACK_TICK
        } else {
            MAINTENANCE_TICK
        };
        let due = self.with_next_pulse(self.last_tick_at + interval, playback);
        if now < due {
            return None;
        }

        let elapsed = now.duration_since(self.last_tick_at);
        self.last_tick_at = now;
        let lateness = now.duration_since(due);
        let request_snapshot = false;
        Some(RuntimeAdvance {
            elapsed,
            lateness,
            request_snapshot,
        })
    }

    pub(crate) fn display_snapshot_due(
        &self,
        now: Instant,
        runner: &NativeRunner,
        playback: &PlaybackRuntime,
    ) -> DisplaySnapshotDue {
        if self
            .snapshot_retry_at
            .is_some_and(|retry_at| retry_at > now)
            && !is_playing(playback)
        {
            return DisplaySnapshotDue::default();
        }
        let last = Some(self.last_accepted_snapshot_at);
        let timed = if is_playing(playback) {
            runner.next_timed_display_snapshot_deadline_after(last)
        } else {
            runner.next_display_state_deadline_after(last)
        };
        DisplaySnapshotDue {
            one_shot: timed.is_some_and(|deadline| deadline <= now),
            continuous: if is_playing(playback) {
                now.duration_since(self.last_snapshot_attempt_at) >= SNAPSHOT_TICK
            } else {
                runner
                    .next_continuous_display_snapshot_deadline(
                        self.last_snapshot_attempt_at,
                        SNAPSHOT_TICK,
                    )
                    .is_some_and(|deadline| deadline <= now)
            },
        }
    }

    pub(crate) fn record_snapshot_attempt(
        &mut self,
        now: Instant,
        due: DisplaySnapshotDue,
        revision_before: u64,
        revision_after: u64,
    ) {
        self.last_snapshot_attempt_at = now;
        self.observe_snapshot_revision(now, revision_before, revision_after);
        if due.one_shot && revision_after == revision_before {
            self.snapshot_retry_at = Some(now + SNAPSHOT_RETRY_DELAY);
        } else if due.one_shot {
            self.snapshot_retry_at = None;
        }
    }

    pub(crate) fn record_native_scene_capture(&mut self, captured_at: Instant, revision: u64) {
        self.last_accepted_snapshot_at = captured_at;
        self.last_snapshot_attempt_at = captured_at;
        self.snapshot_retry_at = None;
        self.presented_snapshot_revision = revision;
    }

    pub(crate) fn snapshot_unpresented(&self, playback: &PlaybackRuntime) -> bool {
        let revision = playback.last_snapshot_revision();
        revision != 0 && revision != self.presented_snapshot_revision
    }

    pub(crate) fn observe_snapshot(&mut self, now: Instant, playback: &PlaybackRuntime) {
        let revision = playback.last_snapshot_revision();
        self.observe_snapshot_revision(now, self.last_accepted_snapshot_revision, revision);
    }

    pub(crate) fn record_runtime_advance_complete(
        &mut self,
        now: Instant,
        playback: &PlaybackRuntime,
        runner_deadline: Option<Instant>,
    ) {
        let realtime_active = runtime_tick_needed(playback, runner_deadline);
        if realtime_active != self.realtime_active {
            self.realtime_active = realtime_active;
            self.last_tick_at = now;
        }
    }

    pub(crate) fn display_snapshot_message(&self, playback: &PlaybackRuntime) -> HostMessage {
        HostMessage::TransportPulseStep {
            pulses: 0,
            source: playback.config().sync_source.clone(),
            at_ppqn_pulse: playback
                .last_status()
                .map(|status| status.current_ppqn_pulse),
            request_snapshot: Some(!is_playing(playback)),
        }
    }

    pub(crate) fn sleep_duration(
        &self,
        now: Instant,
        playback: &PlaybackRuntime,
        runner: &NativeRunner,
    ) -> Duration {
        let realtime_active = runtime_tick_needed(playback, runner_tick_deadline(runner));
        let next_runtime_due = self.with_next_pulse(
            self.last_tick_at
                + if realtime_active {
                    PLAYBACK_TICK
                } else {
                    MAINTENANCE_TICK
                },
            playback,
        );
        let mut next_due = next_runtime_due;
        // An Arp turn due while the transport rests wakes the loop on time, not on the next tick;
        // one still due after its tick, as after a failed dispatch, waits a millisecond, so the
        // loop never spins.
        if let Some(arp_due) = runner.next_arp_deadline() {
            next_due = next_due.min(arp_due.max(now + Duration::from_millis(1)));
        }
        if is_internal_playing(playback) {
            next_due =
                next_due.min((self.last_snapshot_attempt_at + SNAPSHOT_TICK).max(next_runtime_due));
        }
        if let Some(display_deadline) = self.display_snapshot_deadline(runner) {
            let display_wake = if display_deadline > now {
                display_deadline
            } else {
                self.past_due_display_wake(now, is_playing(playback))
            };
            next_due = next_due.min(display_wake);
        }
        let max_sleep = if playback.config().sync_source == SyncSource::External {
            EXTERNAL_CLOCK_SLEEP_MAX
        } else {
            SLEEP_MAX
        };
        next_due
            .checked_duration_since(now)
            .unwrap_or(Duration::ZERO)
            .min(max_sleep)
    }

    /// The runtime also wakes exactly when the next internal pulse or scheduled note-off is due,
    /// so the tick only bounds UI work and adds nothing to musical timing.
    fn with_next_pulse(&self, tick_due: Instant, playback: &PlaybackRuntime) -> Instant {
        [
            playback.time_until_next_pulse(),
            playback.time_until_next_scheduled_midi(),
        ]
        .into_iter()
        .flatten()
        .fold(tick_due, |due, until| due.min(self.last_tick_at + until))
    }

    fn display_snapshot_deadline(&self, runner: &NativeRunner) -> Option<Instant> {
        let timed =
            runner.next_timed_display_snapshot_deadline_after(Some(self.last_accepted_snapshot_at));
        let continuous = runner.next_continuous_display_snapshot_deadline(
            self.last_snapshot_attempt_at,
            SNAPSHOT_TICK,
        );
        [timed, continuous].into_iter().flatten().min()
    }

    pub(crate) fn observe_snapshot_revision(
        &mut self,
        now: Instant,
        revision_before: u64,
        revision_after: u64,
    ) {
        if revision_after == revision_before
            || revision_after == 0
            || revision_after == self.last_accepted_snapshot_revision
        {
            return;
        }
        self.last_accepted_snapshot_revision = revision_after;
        self.last_accepted_snapshot_at = now;
        self.last_snapshot_attempt_at = now;
    }

    /// A due transient waits for the scene pump, which submits at most once per snapshot tick
    /// and keeps it pending until the render worker accepts it; waking any earlier would spin.
    fn past_due_display_wake(&self, now: Instant, playing: bool) -> Instant {
        match self.snapshot_retry_at {
            Some(retry_at) if !playing || retry_at > now => retry_at,
            _ if playing => now + PLAYBACK_TICK,
            _ => {
                let next_scene = self.last_accepted_snapshot_at + SNAPSHOT_TICK;
                if next_scene > now {
                    next_scene
                } else {
                    now + PLAYBACK_TICK
                }
            }
        }
    }
}

/// When the runner next needs a tick of its own between clock pulses: an XY glide, or an Arp
/// turn due while the transport does not play.
pub(crate) fn runner_tick_deadline(runner: &NativeRunner) -> Option<Instant> {
    runner
        .next_xy_glide_deadline()
        .or_else(|| runner.next_arp_deadline())
}

pub(crate) fn runtime_tick_needed(
    playback: &PlaybackRuntime,
    runner_deadline: Option<Instant>,
) -> bool {
    playback.has_scheduled_midi()
        || is_internal_playing(playback)
        || playback.time_until_next_pulse().is_some()
        || runner_deadline.is_some()
}

pub(crate) fn is_internal_playing(playback: &PlaybackRuntime) -> bool {
    playback.config().sync_source == SyncSource::Internal
        && playback
            .last_status()
            .is_some_and(|status| status.transport == RuntimeTransportState::Playing)
}

pub(crate) fn is_playing(playback: &PlaybackRuntime) -> bool {
    playback
        .last_status()
        .is_some_and(|status| status.transport == RuntimeTransportState::Playing)
}

pub(crate) fn prepare_dispatch_message(
    playback: &PlaybackRuntime,
    message: HostMessage,
) -> HostMessage {
    match message {
        HostMessage::DeviceInput {
            input,
            request_snapshot: None,
        } if is_playing(playback) => HostMessage::DeviceInput {
            input,
            request_snapshot: Some(false),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod xy_glide_tests;
