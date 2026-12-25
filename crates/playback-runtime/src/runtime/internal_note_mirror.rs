use super::{HostAdapter, PlaybackRuntime, RuntimeConfig};
use crate::protocol::{PadEvent, RuntimeAdapterError};
use platform_core::MusicalEvent;
use realtime_engine::synth::{
    BEND_LSB, BEND_MSB, FORGET_FILTER_CC, MIRROR_BEND_LSB, MIRROR_BEND_MSB,
};
use std::collections::BTreeSet;

/// Held internal-instrument notes copied to MIDI out, keyed by `(channel, note)`. Timed notes
/// are not kept: their scheduled note-offs end them.
pub(super) type MirroredHeldNotes = BTreeSet<(u8, u8)>;

/// Drum and Sampler hits are one-shots, so their MIDI copy is a fixed-length note.
const MIRRORED_TILE_HIT_MS: u32 = 100;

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
                controller: BEND_MSB | BEND_LSB,
                ..
            } => return Ok(()),
            MusicalEvent::Cc {
                channel,
                controller: MIRROR_BEND_MSB,
                value,
            } => {
                self.internal_bend_msb[usize::from(channel & 0x0F)] = value;
                return Ok(());
            }
            MusicalEvent::Cc {
                channel,
                controller: MIRROR_BEND_LSB,
                value,
            } => {
                let at = usize::from(channel & 0x0F);
                let position = u16::from(self.internal_bend_msb[at]) << 7 | u16::from(value);
                self.internal_bend[at] = position;
                if copies_channel(&self.config, channel) {
                    self.send_mirrored_bend(channel, position, host)?;
                }
                return Ok(());
            }
            MusicalEvent::Cc {
                controller: FORGET_FILTER_CC,
                ..
            } => return Ok(()),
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

    /// Plays a Drum or Sampler tile's hit or release, in order with the presses and releases of its tile, and,
    /// when Send MIDI is all, copies a hit to MIDI out as its GM note on the slot's channel.
    pub(super) fn play_pad_event<H: HostAdapter>(
        &mut self,
        event: &PadEvent,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        let step_at = self.sequenced_at;
        self.sounding_notes
            .order_pad_event(event, &mut self.sequenced_at, host.now());
        let result = self.play_ordered_pad_event(event, host);
        self.sequenced_at = step_at;
        result
    }

    fn play_ordered_pad_event<H: HostAdapter>(
        &mut self,
        event: &PadEvent,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        host.handle_pad_event(event, self.sequenced_at)?;
        let PadEvent::Hit(hit) = event else {
            return Ok(());
        };
        if !copies_channel(&self.config, hit.instrument_slot) {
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

    fn send_mirrored_bend<H: HostAdapter>(
        &mut self,
        channel: u8,
        position: u16,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        for (controller, value) in [
            (BEND_MSB, (position >> 7) as u8),
            (BEND_LSB, (position & 0x7F) as u8),
        ] {
            self.send_musical_event_midi(
                MusicalEvent::Cc {
                    channel,
                    controller,
                    value,
                },
                true,
                host,
            )?;
        }
        self.mirrored_bend[usize::from(channel & 0x0F)] = position;
        Ok(())
    }

    /// A channel `next` stops copying leaves MIDI out's bend at center, and one it starts to copy
    /// gets its slot's bend at once, so external gear is never left bent or out of step.
    pub(super) fn resync_mirrored_bends<H: HostAdapter>(
        &mut self,
        next: &RuntimeConfig,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        for channel in 0..16u8 {
            let at = usize::from(channel);
            let wanted = if copies_channel(next, channel) {
                self.internal_bend[at]
            } else {
                8192
            };
            if wanted != self.mirrored_bend[at] {
                self.send_mirrored_bend(channel, wanted, host)?;
            }
        }
        Ok(())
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

/// Whether `event` tells MIDI out an internal slot's bend, which is kept even while nothing is
/// copied so a channel that starts to be copied can be brought up to it.
pub(super) fn is_bend_share(event: &MusicalEvent) -> bool {
    matches!(
        event,
        MusicalEvent::Cc {
            controller: MIRROR_BEND_MSB | MIRROR_BEND_LSB,
            ..
        }
    )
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
