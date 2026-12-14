//! Notes Thru for the keyboard's controls: what a MIDI Inst. slot's Live Inst layer hears of the
//! mod wheel, pedal and pressures is passed on to the slot's channel.

use super::{InstrumentType, NativeRunner, LAYER_COUNT};
use crate::runtime::{MidiControlChange, CHANNEL_PRESSURE, POLY_PRESSURE};
use platform_core::MusicalEvent;
use realtime_engine::synth::{OUT_CHANNEL_PRESSURE, OUT_POLY_KEY, OUT_POLY_PRESSURE};

impl NativeRunner {
    /// Notes Thru passes the keyboard's mod wheel (CC 1), sustain pedal (CC 64), channel pressure
    /// and poly pressure on to the MIDI Inst. slot its layer's Live Inst is, on that slot's
    /// channel; a poly pressure's key moves with In Transp. like the key's note.
    pub(super) fn forward_keyboard_control(&mut self, change: &MidiControlChange) {
        let layer = usize::from(change.channel);
        if !(self.midi.notes_in && self.midi.notes_thru) || layer >= LAYER_COUNT {
            return;
        }
        let Some(instrument) = self.layers[layer]
            .link
            .live_target()
            .and_then(|slot| self.instruments.get(slot))
            .filter(|instrument| instrument.kind == InstrumentType::Midi)
        else {
            return;
        };
        let Some(channel) = instrument.midi_output_channel() else {
            return;
        };
        let cc = |controller, value| MusicalEvent::Cc {
            channel,
            controller,
            value,
        };
        let events = match change.controller {
            1 | 64 => vec![cc(change.controller, change.value)],
            CHANNEL_PRESSURE => vec![cc(OUT_CHANNEL_PRESSURE, change.value)],
            POLY_PRESSURE => {
                let offset = if self.midi.notes_in_transpose {
                    self.play_transpose_offset_for_layer(layer)
                } else {
                    0
                };
                let note = (i16::from(change.detail) + i16::from(offset)).clamp(0, 127) as u8;
                vec![cc(OUT_POLY_KEY, note), cc(OUT_POLY_PRESSURE, change.value)]
            }
            _ => return,
        };
        self.pending_note_offs.midi.extend(events);
    }
}
