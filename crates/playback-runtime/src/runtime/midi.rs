use super::internal_note_mirror::copies_channel;
use super::{HostAdapter, MidiControlChange, MidiNote, PlaybackRuntime, ScheduledMidiMessage};
use crate::protocol::{RuntimeAdapterError, RuntimeErrorDomain, RuntimeOperation};
use platform_core::MusicalEvent;
use std::time::{Duration, Instant};

/// MIDI 1.0's release velocity for a sender without one.
pub(super) const NOTE_OFF_VELOCITY: u8 = 64;

/// As in MIDI, a note-on at velocity 0 is its note's note-off; no reader past here sees one.
fn silent_on_as_off(event: MusicalEvent) -> MusicalEvent {
    match event {
        MusicalEvent::NoteOn {
            channel,
            note,
            velocity: 0,
            ..
        } => MusicalEvent::NoteOff { channel, note },
        event => event,
    }
}

impl PlaybackRuntime {
    pub(super) fn schedule_musical_events<H: HostAdapter>(
        &mut self,
        events: Vec<MusicalEvent>,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        let step_at = self.sequenced_at;
        let mut result = Ok(());
        for event in events.into_iter().map(silent_on_as_off) {
            let mut at = step_at;
            let copied = matches!(event, MusicalEvent::NoteOn { channel, .. }
                | MusicalEvent::NoteOff { channel, .. }
                if copies_channel(&self.config, channel));
            if !self
                .sounding_notes
                .admit(true, copied, &event, self.now, &mut at, host.now())
            {
                continue;
            }
            self.sequenced_at = at;
            result = result.and(self.schedule_musical_event(event, host));
        }
        self.sequenced_at = step_at;
        result
    }

    fn schedule_musical_event<H: HostAdapter>(
        &mut self,
        event: MusicalEvent,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if super::internal_note_mirror::is_bend_share(&event) {
            return self.mirror_internal_event(event, host);
        }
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
            self.hold_bends(&events);
            return Ok(());
        }
        let step_at = self.sequenced_at;
        let mut result = Ok(());
        for event in events.into_iter().map(silent_on_as_off) {
            let mut at = step_at;
            let copied = matches!(event, MusicalEvent::NoteOn { channel, .. }
                | MusicalEvent::NoteOff { channel, .. }
                if copies_channel(&self.config, channel));
            if !self
                .sounding_notes
                .admit(false, copied, &event, self.now, &mut at, host.now())
            {
                continue;
            }
            self.sequenced_at = at;
            result = result.and(self.send_musical_event_midi(event, false, host));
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
            MusicalEvent::NoteOff { channel, note } => {
                // A note-off that reaches a one-shot before its length ends is its only end.
                let note_off = [0x80 | (channel & 0x0F), note.min(127), NOTE_OFF_VELOCITY];
                let at = self
                    .cut_scheduled_end(note_off)
                    .unwrap_or(self.sequenced_at);
                self.send_midi_message(&note_off, at, RuntimeOperation::MidiEvent, host)?;
            }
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
                    &[0x90 | (channel & 0x0F), note.min(127), velocity.min(127)],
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
            MusicalEvent::Cc {
                channel,
                controller,
                value,
            } => self.send_control_change_midi(channel, controller, value, host)?,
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
        }) || self.relaying_control.is_some_and(|passed| {
            MidiControlChange::parse(bytes).is_some_and(|sent| {
                (sent.controller, sent.value, sent.detail)
                    == (passed.controller, passed.value, passed.detail)
            })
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

    /// Sends the Gate note-offs still waiting before the MIDI ports move, to the port their
    /// notes went to; a failed send drops them and latches the MIDI error.
    pub(super) fn send_waiting_midi_note_offs<H: HostAdapter>(&mut self, host: &mut H) {
        if let Err(error) = self.flush_scheduled_midi_now(host) {
            self.clear_scheduled_midi();
            self.latch_adapter_failure(
                error,
                crate::protocol::RuntimeErrorDomain::Midi,
                RuntimeOperation::MidiMessage,
                None,
                None,
            );
        }
    }

    pub(super) fn clear_scheduled_midi(&mut self) {
        self.scheduled_note_offs.clear();
        self.scheduled_note_offs_dirty = false;
    }
}
