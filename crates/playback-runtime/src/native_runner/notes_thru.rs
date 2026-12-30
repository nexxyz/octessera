//! Notes Thru for the keyboard's controls: what the layer whose hands play a MIDI Inst. slot hears
//! of the mod wheel, pedal and pressures is passed on to the slot's channel.

use super::{InstrumentType, NativeRunner, LAYER_COUNT};
use crate::runtime::{MidiControlChange, CHANNEL_PRESSURE, POLY_PRESSURE};
use platform_core::MusicalEvent;
use realtime_engine::synth::{OUT_CHANNEL_PRESSURE, OUT_POLY_KEY, OUT_POLY_PRESSURE};

/// The last mod wheel (CC 1), sustain pedal (CC 64) and channel pressure sent on one channel.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ThruControls([u8; 3]);

impl NativeRunner {
    /// Notes Thru passes the keyboard's mod wheel (CC 1), sustain pedal (CC 64), channel pressure
    /// and poly pressure on to the MIDI Inst. slot its layer's hands play, on that slot's
    /// channel; a poly pressure's key moves with In Transp. like the key's note.
    pub(super) fn forward_keyboard_control(&mut self, change: &MidiControlChange) {
        let layer = usize::from(change.channel);
        if !(self.midi.notes_in && self.midi.notes_thru) {
            return;
        }
        let Some(channel) = self.thru_channel(layer) else {
            return;
        };
        let cc = |controller, value| MusicalEvent::Cc {
            channel,
            controller,
            value,
        };
        let held = &mut self.thru_controls[usize::from(channel & 0x0F)].0;
        let events = match change.controller {
            1 | 64 => {
                held[usize::from(change.controller == 64)] = change.value;
                vec![cc(change.controller, change.value)]
            }
            CHANNEL_PRESSURE => {
                held[2] = change.value;
                vec![cc(OUT_CHANNEL_PRESSURE, change.value)]
            }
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

    /// The channel layer `layer`'s controls pass on to: a MIDI Inst. slot's its hands play.
    fn thru_channel(&self, layer: usize) -> Option<u8> {
        self.layers
            .get(layer)?
            .link
            .live_target()
            .and_then(|slot| self.instruments.get(slot))
            .filter(|instrument| instrument.kind == InstrumentType::Midi)?
            .midi_output_channel()
    }

    /// Notes Thru turning off: every channel it left with the mod wheel, the pedal or pressure
    /// away from 0 gets that control back at 0.
    pub(super) fn release_thru_controls(&mut self) {
        self.release_thru_controls_except(0);
    }

    /// A Tile On, type or channel change: a channel no layer's controls pass on to any more
    /// gets its forwarded controls back at 0, as its keys are let up.
    pub(super) fn release_left_thru_controls(&mut self) {
        let kept = (0..LAYER_COUNT)
            .filter_map(|layer| self.thru_channel(layer))
            .fold(0_u16, |kept, channel| kept | 1 << (channel & 0x0F));
        self.release_thru_controls_except(kept);
    }

    fn release_thru_controls_except(&mut self, kept: u16) {
        for (channel, held) in self.thru_controls.iter_mut().enumerate() {
            if kept >> channel & 1 == 1 {
                continue;
            }
            for (slot, controller) in [1, 64, OUT_CHANNEL_PRESSURE].into_iter().enumerate() {
                if std::mem::take(&mut held.0[slot]) != 0 {
                    self.pending_note_offs.midi.push(MusicalEvent::Cc {
                        channel: channel as u8,
                        controller,
                        value: 0,
                    });
                }
            }
        }
    }
}
