//! A Control Change event on its way to MIDI out: the runtime's pseudo controllers above 127 are a
//! pitch bend, most significant half first; any other number is a plain CC.

use super::{HostAdapter, PlaybackRuntime, RuntimeConfig};
use crate::protocol::{RuntimeAdapterError, RuntimeOperation};
use platform_core::MusicalEvent;
use realtime_engine::synth::{BEND_LSB, BEND_MSB};

impl PlaybackRuntime {
    pub(super) fn send_control_change_midi<H: HostAdapter>(
        &mut self,
        channel: u8,
        controller: u8,
        value: u8,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        let index = usize::from(channel & 0x0F);
        let value = value.min(127);
        let bytes: Vec<u8> = match controller {
            BEND_MSB => {
                self.bend_msb[index] = value;
                return Ok(());
            }
            BEND_LSB => vec![0xE0 | (channel & 0x0F), value, self.bend_msb[index]],
            _ if controller > 127 => return Ok(()),
            _ => vec![0xB0 | (channel & 0x0F), controller, value],
        };
        self.send_midi_message(&bytes, self.sequenced_at, RuntimeOperation::MidiEvent, host)
    }

    /// Keeps the pitch bends among `events` that MIDI out, being off, does not send.
    pub(super) fn hold_bends(&mut self, events: &[MusicalEvent]) {
        for event in events {
            if let MusicalEvent::Cc {
                channel,
                controller,
                value,
            } = *event
            {
                let index = usize::from(channel & 0x0F);
                match controller {
                    BEND_MSB => self.bend_msb[index] = value.min(127),
                    BEND_LSB => {
                        self.held_bends[index] =
                            Some(u16::from(self.bend_msb[index]) << 7 | u16::from(value.min(127)));
                    }
                    _ => {}
                }
            }
        }
    }

    /// MIDI out turning on under `next` gets each channel's bend held while it was off.
    pub(super) fn send_held_bends<H: HostAdapter>(
        &mut self,
        next: &RuntimeConfig,
        host: &mut H,
    ) -> Result<(), RuntimeAdapterError> {
        if !next.midi_out_enabled {
            return Ok(());
        }
        for channel in 0..16u8 {
            if let Some(position) = self.held_bends[usize::from(channel)].take() {
                for (controller, value) in [
                    (BEND_MSB, (position >> 7) as u8),
                    (BEND_LSB, (position & 0x7F) as u8),
                ] {
                    self.send_control_change_midi(channel, controller, value, host)?;
                }
            }
        }
        Ok(())
    }
}
