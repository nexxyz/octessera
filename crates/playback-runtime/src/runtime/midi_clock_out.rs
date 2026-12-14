//! The runtime status and the transport and clock MIDI that follow it: Start, Continue and Stop, the
//! 24 PPQN clock while playing, and the clock that keeps going while the transport rests.

use super::{HostAdapter, PlaybackRuntime};
use crate::protocol::{
    RuntimeAdapterError, RuntimeOperation, RuntimeStatus, RuntimeStatusState,
    RuntimeTransportState, SyncSource,
};
use std::time::{Duration, Instant};

impl PlaybackRuntime {
    pub(super) fn apply_runtime_status<H: HostAdapter>(
        &mut self,
        status: RuntimeStatus,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if transport_status_resets_origin(self.last_good_status.as_ref(), &status) {
            self.reset_pulse_phase();
        }
        if let Some(error) = status.error.clone() {
            if self.last_good_status.is_none() {
                let mut baseline = status.clone();
                baseline.error = None;
                baseline.message = None;
                baseline.state = match baseline.transport {
                    RuntimeTransportState::Stopped => RuntimeStatusState::Idle,
                    RuntimeTransportState::Playing => RuntimeStatusState::Running,
                    RuntimeTransportState::Paused => RuntimeStatusState::Paused,
                };
                self.last_good_status = Some(baseline);
            }
            self.latch_error(error);
            return Ok(());
        }
        let previous = self.last_good_status.replace(status.clone());
        self.refresh_presented_status();
        let needs_note_cleanup = transport_requires_note_cleanup(previous.as_ref(), &status);
        // Stop ends every scheduled One-Shot end at once; at Pause the runner sends its note-offs,
        // and a One-Shot MIDI note that ignores note-offs rings out its Gate.
        let cleanup_error = if needs_note_cleanup && !self.config.midi_out_enabled {
            self.clear_scheduled_midi();
            None
        } else if needs_note_cleanup && status.transport == RuntimeTransportState::Stopped {
            self.flush_scheduled_midi_now(host).err()
        } else {
            None
        };
        let flush_error = needs_note_cleanup
            .then(|| host.flush_external_midi())
            .transpose()
            .err();
        let transport_error =
            if self.config.midi_out_enabled && status.sync_source == SyncSource::Internal {
                self.send_transport_midi(previous, &status, host).err()
            } else {
                None
            };
        if let Some(error) = cleanup_error.or(flush_error).or(transport_error) {
            return Err(error);
        }
        Ok(())
    }

    fn send_transport_midi<H: HostAdapter>(
        &mut self,
        previous: Option<RuntimeStatus>,
        status: &RuntimeStatus,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if let Some(previous) = previous {
            // An accepted MIDI Start rewinds, also while playing or paused.
            let rewound = status.current_ppqn_pulse < previous.current_ppqn_pulse;
            if status.transport == RuntimeTransportState::Playing
                && (previous.transport != RuntimeTransportState::Playing || rewound)
            {
                let resuming = previous.transport == RuntimeTransportState::Paused && !rewound;
                let at = if previous.transport == RuntimeTransportState::Playing {
                    self.sequenced_at.max(self.after_played_clocks())
                } else {
                    self.sequenced_at
                };
                self.send_midi_message(
                    &[if resuming { 0xFB } else { 0xFA }],
                    at,
                    RuntimeOperation::MidiMessage,
                    host,
                )?;
                if !resuming {
                    self.send_downbeat_clock(status, at, host)?;
                }
            } else if previous.transport == RuntimeTransportState::Playing
                && status.transport != RuntimeTransportState::Playing
            {
                let at = self.after_played_clocks();
                self.send_midi_message(&[0xFC], at, RuntimeOperation::MidiMessage, host)?;
                self.seed_idle_clock();
            }
            self.send_clock_midi(previous.current_ppqn_pulse, status, host)?;
        } else if status.transport == RuntimeTransportState::Playing {
            self.send_midi_message(
                &[0xFA],
                self.sequenced_at,
                RuntimeOperation::MidiMessage,
                host,
            )?;
            self.send_downbeat_clock(status, self.sequenced_at, host)?;
            self.send_clock_midi(0, status, host)?;
        }
        Ok(())
    }

    /// The stamp after the clocks of the pulses played, which may still wait for their stamps.
    fn after_played_clocks(&self) -> Option<Instant> {
        self.runtime_instant(self.now)
            .and_then(|now| now.checked_add(self.sequenced_delay))
    }

    /// Receivers start on the first clock after Start, so it goes out with Start at pulse 0.
    fn send_downbeat_clock<H: HostAdapter>(
        &mut self,
        status: &RuntimeStatus,
        at: Option<Instant>,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if self.config.midi_clock_out_enabled && status.transport == RuntimeTransportState::Playing
        {
            self.last_clock_at = at;
            self.send_midi_message(&[0xF8], at, RuntimeOperation::MidiMessage, host)?;
        }
        Ok(())
    }

    /// Clock Out keeps its 24 PPQN clock going while the transport rests, Start/Stop/Continue
    /// still marking it; playing sends its own clocks from the pulses it steps.
    pub(super) fn idle_clock_runs(&self) -> bool {
        self.config.midi_out_enabled
            && self.config.midi_clock_out_enabled
            && self.config.sync_source == SyncSource::Internal
            && self
                .last_good_status
                .as_ref()
                .is_some_and(|status| status.transport != RuntimeTransportState::Playing)
    }

    /// Sends the clocks due while the transport rests, each stamped at its own time on the grid
    /// the playing clocks left off on, so none can precede a Stop.
    pub(super) fn send_idle_clocks<H: HostAdapter>(
        &mut self,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if !self.idle_clock_runs() {
            self.idle_next_clock = None;
            return Ok(());
        }
        if self.clock_anchor.is_none() {
            self.clock_anchor = Some((host.now(), self.now));
        }
        let Some(period) = self.idle_clock_period() else {
            return Ok(());
        };
        let mut next = self.idle_next_clock.unwrap_or(self.now);
        if self.now.saturating_sub(next) > Duration::from_secs(1) {
            next = self.now;
        }
        while next <= self.now {
            let at = self
                .runtime_instant(next)
                .and_then(|at| at.checked_add(self.sequenced_delay));
            self.idle_next_clock = Some(next + period);
            self.send_midi_message(&[0xF8], at, RuntimeOperation::MidiMessage, host)?;
            next += period;
        }
        Ok(())
    }

    pub(super) fn idle_clock_period(&self) -> Option<Duration> {
        (self.config.bpm.is_finite() && self.config.bpm > 0.0)
            .then(|| Duration::from_secs_f64(2.5 / self.config.bpm))
    }

    /// A transport that stops carries on the clock grid it was playing, one clock after its last.
    fn seed_idle_clock(&mut self) {
        if !self.idle_clock_runs() {
            return;
        }
        let last = self
            .last_clock_at
            .and_then(|at| self.stamp_runtime_time(at));
        self.idle_next_clock = last
            .zip(self.idle_clock_period())
            .map(|(last, period)| (last + period).max(self.now));
    }

    fn send_clock_midi<H: HostAdapter>(
        &mut self,
        from_ppqn_pulse: u64,
        status: &RuntimeStatus,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if self.config.midi_clock_out_enabled
            && status.transport == RuntimeTransportState::Playing
            && status.current_ppqn_pulse > from_ppqn_pulse
        {
            let clocks = status.current_ppqn_pulse - from_ppqn_pulse;
            let clocks = u32::try_from(clocks).unwrap_or(u32::MAX);
            for clock in 0..clocks {
                let at = self.clock_stamp(clock, clocks, &status.sync_source);
                self.last_clock_at = at;
                self.send_midi_message(&[0xF8], at, RuntimeOperation::MidiMessage, host)?;
            }
        }
        Ok(())
    }
}

pub(super) fn transport_requires_note_cleanup(
    previous: Option<&RuntimeStatus>,
    status: &RuntimeStatus,
) -> bool {
    previous.is_some_and(|previous| previous.transport.change_stops_playing(&status.transport))
}

fn transport_status_resets_origin(
    previous: Option<&RuntimeStatus>,
    status: &RuntimeStatus,
) -> bool {
    status.transport == RuntimeTransportState::Stopped
        || (status.transport == RuntimeTransportState::Playing
            && previous
                .is_some_and(|previous| previous.transport == RuntimeTransportState::Stopped))
        || previous.is_some_and(|previous| status.current_ppqn_pulse < previous.current_ppqn_pulse)
}
