use super::internal_note_mirror::copies_channel;
use super::{HostAdapter, MidiNote, PlaybackRuntime, ScheduledMidiMessage};
use crate::protocol::{
    RuntimeAdapterError, RuntimeErrorDomain, RuntimeOperation, RuntimeStatus, RuntimeStatusState,
    RuntimeTransportState, SyncSource,
};
use platform_core::MusicalEvent;
use realtime_engine::synth::{
    BEND_LSB, BEND_MSB, OUT_CHANNEL_PRESSURE, OUT_POLY_KEY, OUT_POLY_PRESSURE,
};
use std::time::{Duration, Instant};

/// MIDI 1.0's release velocity for a sender without one.
pub(super) const NOTE_OFF_VELOCITY: u8 = 64;

impl PlaybackRuntime {
    pub(super) fn schedule_musical_events<H: HostAdapter>(
        &mut self,
        events: Vec<MusicalEvent>,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        let step_at = self.sequenced_at;
        let mut result = Ok(());
        for event in events {
            let mut at = step_at;
            let copied = matches!(event, MusicalEvent::NoteOn { channel, .. }
                if copies_channel(&self.config, channel));
            if !self
                .sounding_notes
                .admit(true, copied, &event, self.now, &mut at, host.now())
            {
                continue;
            }
            self.sequenced_at = at;
            let sent = self.schedule_musical_event(event, host);
            result = result.and(sent);
        }
        self.sequenced_at = step_at;
        result
    }

    fn schedule_musical_event<H: HostAdapter>(
        &mut self,
        event: MusicalEvent,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        match host.handle_musical_event(&event, self.sequenced_at) {
            Ok(()) => self.clear_error(RuntimeOperation::MusicalEvent),
            Err(error) => {
                return Err(RuntimeAdapterError::from_facts(error.facts.with_context(
                    RuntimeErrorDomain::Audio,
                    RuntimeOperation::MusicalEvent,
                    None,
                    None,
                )))
            }
        }
        if self.config.midi_out_enabled {
            self.mirror_internal_event(event, host)?;
        }
        Ok(())
    }

    pub(super) fn schedule_midi_events<H: HostAdapter>(
        &mut self,
        events: Vec<MusicalEvent>,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if !self.config.midi_out_enabled {
            return Ok(());
        }
        let step_at = self.sequenced_at;
        let mut result = Ok(());
        for event in events {
            let mut at = step_at;
            let copied = matches!(event, MusicalEvent::NoteOn { channel, .. }
                if copies_channel(&self.config, channel));
            if !self
                .sounding_notes
                .admit(false, copied, &event, self.now, &mut at, host.now())
            {
                continue;
            }
            self.sequenced_at = at;
            let sent = self.send_musical_event_midi(event, false, host);
            result = result.and(sent);
        }
        self.sequenced_at = step_at;
        result
    }

    /// Sends `event` to MIDI out; a timed note's scheduled note-off notes whether it ends a
    /// `mirrored` Send MIDI copy, and a MIDI note takes its key over from a held copy.
    pub(super) fn send_musical_event_midi<H: HostAdapter>(
        &mut self,
        event: MusicalEvent,
        mirrored: bool,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        match event {
            MusicalEvent::NoteOn {
                channel,
                note,
                velocity,
                duration_ms,
            } => {
                let note_off = [0x80 | (channel & 0x0F), note.min(127), NOTE_OFF_VELOCITY];
                if !mirrored && self.mirrored_held_notes.remove(&(channel, note)) {
                    self.send_midi_message(
                        &note_off,
                        self.sequenced_at,
                        RuntimeOperation::MidiEvent,
                        host,
                    )?;
                }
                if let Some(at) = self.cut_scheduled_end(note_off) {
                    self.send_midi_message(&note_off, at, RuntimeOperation::MidiEvent, host)?;
                }
                self.send_midi_message(
                    &[
                        0x90 | (channel & 0x0F),
                        note.min(127),
                        velocity.clamp(1, 127),
                    ],
                    self.sequenced_at,
                    RuntimeOperation::MidiEvent,
                    host,
                )?;
                if let Some(duration_ms) = duration_ms {
                    let duration = Duration::from_millis(u64::from(duration_ms));
                    let struck_at = self.sequenced_at.map(|at| at.max(host.now()));
                    let at = struck_at.and_then(|at| at.checked_add(duration));
                    let due_at = at.and_then(|at| self.stamp_runtime_time(at));
                    let due_at = due_at.unwrap_or_else(|| {
                        let offset = self.sequenced_at.zip(self.ingest_stamp);
                        let offset = offset.map_or(Duration::ZERO, |(at, pulse)| {
                            at.saturating_duration_since(pulse)
                        });
                        self.now + offset + duration
                    });
                    self.scheduled_note_offs.push_back(ScheduledMidiMessage {
                        due_at,
                        at,
                        bytes: note_off,
                        mirrored,
                    });
                    self.scheduled_note_offs_dirty = true;
                }
            }
            MusicalEvent::NoteOff { channel, note } => {
                // A note-off that reaches a one-shot before its length ends is its only end.
                let note_off = [0x80 | (channel & 0x0F), note.min(127), NOTE_OFF_VELOCITY];
                let at = self
                    .cut_scheduled_end(note_off)
                    .unwrap_or(self.sequenced_at);
                self.send_midi_message(&note_off, at, RuntimeOperation::MidiEvent, host)?;
            }
            MusicalEvent::Cc {
                channel,
                controller: BEND_MSB,
                value,
            } => self.bend_msb[usize::from(channel & 0x0F)] = value.min(127),
            MusicalEvent::Cc {
                channel,
                controller: BEND_LSB,
                value,
            } => {
                let bend = [
                    0xE0 | (channel & 0x0F),
                    value.min(127),
                    self.bend_msb[usize::from(channel & 0x0F)],
                ];
                self.send_midi_message(
                    &bend,
                    self.sequenced_at,
                    RuntimeOperation::MidiEvent,
                    host,
                )?;
            }
            MusicalEvent::Cc {
                channel,
                controller: OUT_CHANNEL_PRESSURE,
                value,
            } => {
                let bytes = [0xD0 | (channel & 0x0F), value.min(127)];
                self.send_midi_message(
                    &bytes,
                    self.sequenced_at,
                    RuntimeOperation::MidiEvent,
                    host,
                )?;
            }
            MusicalEvent::Cc {
                channel,
                controller: OUT_POLY_KEY,
                value,
            } => self.poly_key[usize::from(channel & 0x0F)] = value.min(127),
            MusicalEvent::Cc {
                channel,
                controller: OUT_POLY_PRESSURE,
                value,
            } => {
                let bytes = [
                    0xA0 | (channel & 0x0F),
                    self.poly_key[usize::from(channel & 0x0F)],
                    value.min(127),
                ];
                self.send_midi_message(
                    &bytes,
                    self.sequenced_at,
                    RuntimeOperation::MidiEvent,
                    host,
                )?;
            }
            MusicalEvent::Cc {
                channel,
                controller,
                value,
            } => {
                self.send_midi_message(
                    &[0xB0 | (channel & 0x0F), controller.min(127), value.min(127)],
                    self.sequenced_at,
                    RuntimeOperation::MidiEvent,
                    host,
                )?;
            }
        }
        Ok(())
    }

    /// Takes the one-shot end still scheduled as `note_off` when a note-off or a new note-on of
    /// its key, stamped `sequenced_at`, cuts it, and returns when the cut's note-off leaves: at the
    /// earlier of the cut's stamp and when the scheduled end would leave, its own stamp or, unstamped,
    /// the instant it falls due, so it always leaves before a cutting note-on.
    fn cut_scheduled_end(&mut self, note_off: [u8; 3]) -> Option<Option<Instant>> {
        let cut_at = self.sequenced_at;
        let scheduled = self
            .scheduled_note_offs
            .iter()
            .find(|message| message.bytes == note_off)
            .map(|message| message.at.or_else(|| self.runtime_instant(message.due_at)))?;
        self.scheduled_note_offs
            .retain(|message| message.bytes != note_off);
        Some(match (scheduled, cut_at) {
            (Some(off), Some(cut)) => Some(off.min(cut)),
            _ => cut_at,
        })
    }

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

    pub(super) fn send_midi_message<H: HostAdapter>(
        &mut self,
        bytes: &[u8],
        at: Option<Instant>,
        operation: RuntimeOperation,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        let relayed = self.relaying_note.is_some_and(|played| {
            MidiNote::parse(bytes)
                .is_some_and(|sent| (sent.note, sent.velocity) == (played.note, played.velocity))
        });
        let sent_at = at.unwrap_or_else(|| host.now());
        match host.handle_midi_message(bytes, at) {
            Ok(()) => {
                self.sent_midi_notes.remember(bytes, sent_at, relayed);
                self.clear_error(operation);
                Ok(())
            }
            Err(error) => Err(RuntimeAdapterError::from_facts(error.facts.with_context(
                RuntimeErrorDomain::Midi,
                operation,
                None,
                None,
            ))),
        }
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

    pub(super) fn flush_scheduled_midi<H: HostAdapter>(
        &mut self,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if !self.config.midi_out_enabled {
            self.clear_scheduled_midi();
            return Ok(());
        }
        if self.scheduled_note_offs_dirty {
            self.scheduled_note_offs
                .make_contiguous()
                .sort_by_key(|msg| msg.due_at);
            self.scheduled_note_offs_dirty = false;
        }
        while self
            .scheduled_note_offs
            .front()
            .is_some_and(|message| message.due_at <= self.now)
        {
            let (bytes, at) = self
                .scheduled_note_offs
                .front()
                .map(|message| (message.bytes, message.at))
                .expect("front checked");
            self.send_midi_message(&bytes, at, RuntimeOperation::MidiMessage, host)?;
            self.scheduled_note_offs.pop_front();
            // A press of the key sent after this, stamped before it, would be cut by it.
            if let Some(at) = at {
                let copied = copies_channel(&self.config, bytes[0] & 0x0F);
                self.sounding_notes
                    .note_off_sent(bytes[0] & 0x0F, bytes[1], at, copied);
            }
        }
        Ok(())
    }

    pub(super) fn flush_scheduled_midi_now<H: HostAdapter>(
        &mut self,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if !self.config.midi_out_enabled {
            self.clear_scheduled_midi();
            return Ok(());
        }
        // Each note-off keeps its stamp, after its note-on, so the sender's flush that follows
        // drops a note-on still waiting along with it.
        while let Some((bytes, at)) = self
            .scheduled_note_offs
            .front()
            .map(|message| (message.bytes, message.at))
        {
            self.send_midi_message(&bytes, at, RuntimeOperation::MidiMessage, host)?;
            self.scheduled_note_offs.pop_front();
        }
        self.scheduled_note_offs_dirty = false;
        Ok(())
    }

    pub(super) fn clear_scheduled_midi(&mut self) {
        self.scheduled_note_offs.clear();
        self.scheduled_note_offs_dirty = false;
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
