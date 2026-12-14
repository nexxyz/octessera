use super::{HostAdapter, PlaybackRuntime, RuntimeConfig};
use crate::protocol::{RuntimeAdapterError, TileHit};
use platform_core::MusicalEvent;
use realtime_engine::synth::{bend_semitones, BEND_LSB, BEND_MSB};
use std::collections::BTreeSet;

/// Held internal-instrument notes copied to MIDI out, keyed by `(channel, note)`. Timed notes
/// are not kept: their scheduled note-offs end them.
pub(super) type MirroredHeldNotes = BTreeSet<(u8, u8)>;

/// Drum and Sampler hits are one-shots, so their MIDI copy is a fixed-length note.
const MIRRORED_TILE_HIT_MS: u32 = 100;

/// An internal slot's bend is copied as the pitch bend of a standard plus and minus 2 semitones.
const MIRRORED_BEND_RANGE_ST: f32 = 2.0;

impl PlaybackRuntime {
    /// Copies an internal instrument's event to MIDI out; notes only for the channels Send MIDI
    /// all inst. copies, and a note-off only for a note it copied that still sounds and that no
    /// MIDI note on its channel and key struck since: a held one, or a One-Shot one before its
    /// Gate ends.
    pub(super) fn mirror_internal_event<H: HostAdapter>(
        &mut self,
        event: MusicalEvent,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        match event {
            MusicalEvent::Cc {
                channel,
                controller: BEND_MSB,
                value,
            } => {
                self.internal_bend_msb[usize::from(channel & 0x0F)] = value;
                return Ok(());
            }
            MusicalEvent::Cc {
                channel,
                controller: BEND_LSB,
                value,
            } => {
                if !copies_channel(&self.config, channel) {
                    return Ok(());
                }
                let msb = self.internal_bend_msb[usize::from(channel & 0x0F)];
                let semitones = bend_semitones(u16::from(msb) << 7 | u16::from(value));
                let position = (8192.0 + semitones / MIRRORED_BEND_RANGE_ST * 8192.0)
                    .round()
                    .clamp(0.0, 16383.0) as u16;
                for (controller, value) in [(BEND_MSB, position >> 7), (BEND_LSB, position & 0x7F)]
                {
                    self.send_musical_event_midi(
                        MusicalEvent::Cc {
                            channel,
                            controller,
                            value: value as u8,
                        },
                        true,
                        host,
                    )?;
                }
                return Ok(());
            }
            MusicalEvent::Cc { channel, .. } if !copies_channel(&self.config, channel) => {
                return Ok(())
            }
            MusicalEvent::Cc { .. } => {}
            MusicalEvent::NoteOff { channel, note } => {
                let timed_copy = [
                    0x80 | (channel & 0x0F),
                    note.min(127),
                    super::midi::NOTE_OFF_VELOCITY,
                ];
                let timed = self
                    .scheduled_note_offs
                    .iter()
                    .any(|message| message.mirrored && message.bytes == timed_copy);
                if !self.mirrored_held_notes.remove(&(channel, note)) && !timed {
                    return Ok(());
                }
            }
            MusicalEvent::NoteOn { channel, .. } if !copies_channel(&self.config, channel) => {
                return Ok(())
            }
            MusicalEvent::NoteOn {
                channel,
                note,
                duration_ms: None,
                ..
            } => {
                self.mirrored_held_notes.insert((channel, note));
            }
            MusicalEvent::NoteOn { .. } => {}
        }
        self.send_musical_event_midi(event, true, host)
    }

    /// Plays a Drum or Sampler tile hit, in order with the presses and releases of its tile, and,
    /// when Send MIDI is all, copies a struck hit to MIDI out as its GM note on the slot's channel.
    pub(super) fn play_tile_hit<H: HostAdapter>(
        &mut self,
        hit: &TileHit,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        let step_at = self.sequenced_at;
        self.sounding_notes
            .order_tile_hit(hit, &mut self.sequenced_at, host.now());
        let result = self.play_ordered_tile_hit(hit, host);
        self.sequenced_at = step_at;
        result
    }

    fn play_ordered_tile_hit<H: HostAdapter>(
        &mut self,
        hit: &TileHit,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        host.handle_tile_hit(hit, self.sequenced_at)?;
        if hit.velocity == 0 || !copies_channel(&self.config, hit.instrument_slot) {
            return Ok(());
        }
        self.send_ordered_copy(
            MusicalEvent::NoteOn {
                channel: hit.instrument_slot,
                note: hit.midi_note,
                velocity: hit.velocity,
                duration_ms: Some(MIRRORED_TILE_HIT_MS),
            },
            host,
        )
    }

    /// Sends a Send MIDI copy that no internal note of its key ordered, no earlier than the
    /// latest press or release of that key.
    fn send_ordered_copy<H: HostAdapter>(
        &mut self,
        event: MusicalEvent,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        let step_at = self.sequenced_at;
        self.sounding_notes
            .order_copy(&event, &mut self.sequenced_at, host.now());
        let result = self.send_musical_event_midi(event, true, host);
        self.sequenced_at = step_at;
        result
    }

    /// Sends note-offs for the held notes copied to MIDI out whose channel `next` stops copying.
    pub(super) fn end_mirrored_held_notes<H: HostAdapter>(
        &mut self,
        next: &RuntimeConfig,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        let (kept, ended) = std::mem::take(&mut self.mirrored_held_notes)
            .into_iter()
            .partition(|(channel, _)| copies_channel(next, *channel));
        self.mirrored_held_notes = kept;
        for (channel, note) in ended {
            self.send_ordered_copy(MusicalEvent::NoteOff { channel, note }, host)?;
        }
        Ok(())
    }
}

pub(super) fn copies_channel(config: &RuntimeConfig, channel: u8) -> bool {
    config.midi_out_enabled
        && config
            .midi_out_internal_channels
            .checked_shr(u32::from(channel))
            .is_some_and(|channels| channels & 1 != 0)
}

#[cfg(test)]
mod tests;
