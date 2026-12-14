//! Pitch bend per instrument slot. A MIDI keyboard's pitch bend on channel n bends the Live Inst
//! of layer Ln, as its notes play there. An internal slot bends by its Bend Range (semitones at
//! a full bend) and gets its position as two engine Cc events; a MIDI Inst. slot sends the
//! keyboard's pitch bend on its own channel as it came, since the instrument on the other end
//! owns the range.

use super::{InstrumentType, NativeRunner, LAYER_COUNT};
use crate::protocol::RunnerMessage;
use crate::runtime::{MidiControlChange, CHANNEL_PRESSURE, POLY_PRESSURE};
use platform_core::{MusicalEvent, INSTRUMENT_COUNT};
use realtime_engine::synth::{
    bend_position, BEND_LSB, BEND_MSB, OUT_CHANNEL_PRESSURE, OUT_POLY_KEY, OUT_POLY_PRESSURE,
};

pub(crate) const DEFAULT_BEND_RANGE: u8 = 2;
pub(crate) const MAX_BEND_RANGE: u8 = 24;
const CENTER: u16 = 8192;

#[derive(Clone, Debug)]
pub(super) struct SlotBends {
    /// The pitch bend each keyboard channel last sent, 14 bits.
    keyboard: [u16; LAYER_COUNT],
    /// The 14-bit position last sent to each slot, `None` until one went out or after a reset.
    sent: [Option<u16>; INSTRUMENT_COUNT],
}

impl Default for SlotBends {
    fn default() -> Self {
        Self {
            keyboard: [CENTER; LAYER_COUNT],
            sent: [None; INSTRUMENT_COUNT],
        }
    }
}

fn fraction(position: u16) -> f32 {
    (f32::from(position) - f32::from(CENTER)) / f32::from(CENTER)
}

fn cc_pair(channel: u8, position: u16) -> [MusicalEvent; 2] {
    [
        MusicalEvent::Cc {
            channel,
            controller: BEND_MSB,
            value: (position >> 7) as u8,
        },
        MusicalEvent::Cc {
            channel,
            controller: BEND_LSB,
            value: (position & 0x7F) as u8,
        },
    ]
}

impl NativeRunner {
    /// The bend of `slot` as a fraction of its range, -1 to +1.
    fn slot_bend_fraction(&self, slot: usize) -> f32 {
        (0..LAYER_COUNT)
            .filter(|&layer| self.layers[layer].link.live_target() == Some(slot))
            .map(|layer| fraction(self.slot_bends.keyboard[layer]))
            .sum::<f32>()
            .clamp(-1.0, 1.0)
    }

    /// Queues the position of every slot whose bend moved since it was last sent.
    pub(super) fn queue_slot_bends(&mut self) {
        for slot in 0..INSTRUMENT_COUNT {
            let instrument = &self.instruments[slot];
            let fraction = self.slot_bend_fraction(slot);
            let (position, channel, external) = match instrument.kind {
                InstrumentType::Synth
                | InstrumentType::Sampler
                | InstrumentType::Fm
                | InstrumentType::Pluck
                | InstrumentType::Drum => (
                    bend_position(fraction * f32::from(instrument.bend_range)),
                    slot as u8,
                    false,
                ),
                InstrumentType::Midi => {
                    let Some(channel) = instrument.midi_output_channel() else {
                        self.queue_engine_bend(slot, CENTER);
                        continue;
                    };
                    let position = (f32::from(CENTER) + fraction * f32::from(CENTER))
                        .round()
                        .clamp(0.0, 16383.0) as u16;
                    (position, channel, true)
                }
                InstrumentType::MidiDrum | InstrumentType::None => {
                    self.queue_engine_bend(slot, CENTER);
                    continue;
                }
            };
            if self.slot_bends.sent[slot].unwrap_or(CENTER) == position {
                continue;
            }
            self.slot_bends.sent[slot] = Some(position);
            let events = cc_pair(channel, position);
            if external {
                self.pending_note_offs.midi.extend(events);
            } else {
                self.pending_note_offs.audio.extend(events);
            }
        }
    }

    /// Puts an engine slot at `position`, which a slot that is no longer internal needs once to
    /// forget the bend it had.
    fn queue_engine_bend(&mut self, slot: usize, position: u16) {
        if self.slot_bends.sent[slot].unwrap_or(CENTER) != position {
            self.slot_bends.sent[slot] = Some(position);
            self.pending_note_offs
                .audio
                .extend(cc_pair(slot as u8, position));
        }
    }

    /// A keyboard's pitch bend on `change.channel` bends the Live Inst of its layer.
    pub(super) fn send_keyboard_bend(
        &mut self,
        change: MidiControlChange,
    ) -> Result<Vec<RunnerMessage>, String> {
        let layer = usize::from(change.channel);
        if self.midi.notes_in && layer < LAYER_COUNT {
            self.slot_bends.keyboard[layer] = change.bend14();
            self.queue_slot_bends();
        }
        self.messages_without_snapshot()
    }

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

    /// A patch load or Panic: every slot that was sent a bend goes to no bend.
    pub(super) fn reset_all_slot_bends(&mut self) {
        self.reset_keyboard_bend(None);
    }

    /// Back to no keyboard bend: Reset All Controllers on `channel`, Notes In turning off, a
    /// Panic or a patch load. Every channel when `channel` is `None`.
    pub(super) fn reset_keyboard_bend(&mut self, channel: Option<u8>) {
        for (layer, position) in self.slot_bends.keyboard.iter_mut().enumerate() {
            if channel.is_none_or(|channel| usize::from(channel) == layer) {
                *position = CENTER;
            }
        }
        self.queue_slot_bends();
    }
}
