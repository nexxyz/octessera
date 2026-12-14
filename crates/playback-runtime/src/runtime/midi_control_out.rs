//! A Control Change event on its way to MIDI out: the runtime's pseudo controllers above 127 are a
//! pitch bend (most significant half first), a channel pressure, and a poly pressure with its key
//! sent before it; any other number is a plain CC.

use super::{HostAdapter, PlaybackRuntime};
use crate::protocol::{RuntimeAdapterError, RuntimeOperation};
use realtime_engine::synth::{
    BEND_LSB, BEND_MSB, OUT_CHANNEL_PRESSURE, OUT_POLY_KEY, OUT_POLY_PRESSURE,
};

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
            OUT_POLY_KEY => {
                self.poly_key[index] = value;
                return Ok(());
            }
            BEND_LSB => vec![0xE0 | (channel & 0x0F), value, self.bend_msb[index]],
            OUT_CHANNEL_PRESSURE => vec![0xD0 | (channel & 0x0F), value],
            OUT_POLY_PRESSURE => vec![0xA0 | (channel & 0x0F), self.poly_key[index], value],
            _ if controller > 127 => return Ok(()),
            _ => vec![0xB0 | (channel & 0x0F), controller, value],
        };
        self.send_midi_message(&bytes, self.sequenced_at, RuntimeOperation::MidiEvent, host)
    }
}
