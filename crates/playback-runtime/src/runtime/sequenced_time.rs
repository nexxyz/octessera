//! Musical time in the host `Instant` domain. Starting internal playback anchors the runtime clock
//! at `HostAdapter::now`; every pulse then has an exact instant on that grid, and sequenced output
//! is stamped that instant plus the output delay so the engine and MIDI sender can place it exactly.

use super::{HostAdapter, PlaybackRuntime};
use crate::protocol::{RunnerMessage, RuntimeStatus, RuntimeTransportState, SyncSource};
use std::time::{Duration, Instant};

/// A longer catch-up reaches the runner as one step stamped like its first pulse, which places
/// each pulse's output at its own time after it.
const SEPARATELY_STAMPED_PULSES: u32 = 4;

/// The delay until the host sets the one its audio output needs.
pub(super) const DEFAULT_SEQUENCED_OUTPUT_DELAY: Duration = Duration::from_millis(8);

impl PlaybackRuntime {
    pub fn set_sequenced_output_delay(&mut self, delay: Duration) {
        self.sequenced_delay = delay;
    }

    /// The host instant the current internal playback started at.
    pub fn clock_origin(&self) -> Option<Instant> {
        self.clock_anchor.map(|(origin, _)| origin)
    }

    /// Time from the last advance until the next internal pulse, or a resting Clock Out's clock,
    /// is due.
    pub fn time_until_next_pulse(&self) -> Option<Duration> {
        let playing = self.config.sync_source == SyncSource::Internal
            && self
                .last_good_status
                .as_ref()
                .is_some_and(|status| status.transport == RuntimeTransportState::Playing);
        if playing {
            return self
                .pulse_phase
                .nanos_until_next_pulse(self.config.bpm)
                .map(nanos);
        }
        self.idle_clock_runs().then(|| {
            self.idle_next_clock
                .map_or(Duration::ZERO, |next| next.saturating_sub(self.now))
        })
    }

    /// Stamp for pulse `index` of the `count` pulses the last advance emitted.
    pub(super) fn pulse_stamp(&self, index: u32, count: u32) -> Option<Instant> {
        let (anchor, anchor_now) = self.clock_anchor?;
        let since = self
            .pulse_phase
            .nanos_since_pulse(count.saturating_sub(index + 1), self.config.bpm)?;
        let elapsed = self.now.saturating_sub(anchor_now).as_nanos();
        let pulse_at = match elapsed.checked_sub(since) {
            Some(after) => anchor.checked_add(nanos(after))?,
            None => anchor.checked_sub(nanos(since - elapsed))?,
        };
        pulse_at.checked_add(self.sequenced_delay)
    }

    /// The host instant of the internal clock's runtime time `at`, when a message sent unstamped
    /// then leaves.
    pub(super) fn runtime_instant(&self, at: Duration) -> Option<Instant> {
        if self.config.sync_source != SyncSource::Internal {
            return None;
        }
        let (anchor, anchor_now) = self.clock_anchor?;
        match at.checked_sub(anchor_now) {
            Some(after) => anchor.checked_add(after),
            None => anchor.checked_sub(anchor_now - at),
        }
    }

    /// The runtime time an internal-clock stamp sounds at, the inverse of `pulse_stamp`.
    pub(super) fn stamp_runtime_time(&self, at: Instant) -> Option<Duration> {
        if self.config.sync_source != SyncSource::Internal {
            return None;
        }
        let (anchor, anchor_now) = self.clock_anchor?;
        let sounds_at = at.checked_sub(self.sequenced_delay)?;
        Some(match sounds_at.checked_duration_since(anchor) {
            Some(after) => anchor_now.saturating_add(after),
            None => anchor_now.saturating_sub(anchor.duration_since(sounds_at)),
        })
    }

    /// Stamp for clock `index` of the `count` a step's status counts: on the internal clock each
    /// at its own pulse after the step's stamp, its first pulse; an external clock's read has no
    /// time for its pulses, so all of them leave at its stamp.
    pub(super) fn clock_stamp(
        &self,
        index: u32,
        count: u32,
        source: &SyncSource,
    ) -> Option<Instant> {
        let at = self.sequenced_at?;
        if index == 0 || *source != SyncSource::Internal {
            return Some(at);
        }
        let last = count - 1;
        let bpm = self.config.bpm;
        let first = self.pulse_phase.nanos_since_pulse(last, bpm);
        let own = self.pulse_phase.nanos_since_pulse(last - index, bpm);
        match first.zip(own) {
            Some((first, own)) => at.checked_add(nanos(first - own)),
            None => Some(at),
        }
    }

    /// A status that starts internal playback anchors musical time at the host clock, and the
    /// ingest that carries it (origin steps, Start, downbeat clock) is stamped at the origin.
    pub(super) fn transport_start_stamp<H: HostAdapter>(
        &mut self,
        messages: &[RunnerMessage],
        host: &H,
    ) -> Option<Instant> {
        let status = messages.iter().find_map(|message| match message {
            RunnerMessage::RuntimeStatus { status } => Some(status),
            _ => None,
        })?;
        if !starts_internal_playback(self.last_good_status.as_ref(), status) {
            return None;
        }
        let origin = if self.idle_clock_runs() {
            // Clock Out has been ticking: the start lands on its next clock.
            let next = self
                .idle_next_clock
                .and_then(|next| self.runtime_instant(next));
            self.reset_pulse_phase();
            next.unwrap_or_else(|| host.now())
        } else {
            host.now()
        };
        self.clock_anchor = Some((origin, self.now));
        origin.checked_add(self.sequenced_delay)
    }
}

/// Pulses per runner step: one each, so every pulse gets its own stamp, unless catching up.
pub(super) fn pulses_per_step(pulses: u32) -> u32 {
    if pulses <= SEPARATELY_STAMPED_PULSES {
        1
    } else {
        pulses
    }
}

fn starts_internal_playback(previous: Option<&RuntimeStatus>, status: &RuntimeStatus) -> bool {
    status.error.is_none()
        && status.sync_source == SyncSource::Internal
        && status.transport == RuntimeTransportState::Playing
        && previous.is_none_or(|previous| previous.transport != RuntimeTransportState::Playing)
}

fn nanos(value: u128) -> Duration {
    Duration::from_nanos(u64::try_from(value).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests;
