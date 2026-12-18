//! Bends coming to rest: Panic, a patch load, Reset, Clone, a Bend lane switched off and a
//! keyboard's Reset All Controllers put a slot's bend back where it starts, Stop drops an internal
//! slot's lane bend, and Panic sends every bend again for gear that lost it.

use super::bend_wire::cc_pair;
use super::CENTER;
use crate::native_runner::{InstrumentType, NativeRunner};
use platform_core::INSTRUMENT_COUNT;

impl NativeRunner {
    /// A Bend lane switched off: `slot` goes back to its own bend.
    pub(in crate::native_runner) fn forget_lane_bend(&mut self, slot: usize) {
        self.slot_bends.lane[slot] = None;
        self.queue_slot_bends();
    }

    /// Stop: every internal slot drops its Link Bend lane's tile bend, and its engine slot goes
    /// back to its own bend. Send MIDI's copy keeps the tile's bend, as external MIDI does, until
    /// the slot's bend moves again; a MIDI Inst. keeps its lane bend.
    pub(in crate::native_runner) fn rest_internal_lane_bends(&mut self) {
        for slot in 0..INSTRUMENT_COUNT {
            let internal = match self.instruments[slot].kind {
                InstrumentType::Synth
                | InstrumentType::Sampler
                | InstrumentType::Fm
                | InstrumentType::Pluck
                | InstrumentType::Drum => true,
                InstrumentType::Midi | InstrumentType::MidiDrum | InstrumentType::None => false,
            };
            if !internal || self.slot_bends.lane[slot].take().is_none() {
                continue;
            }
            let (want, _) = self.wanted_bend(slot, self.slot_bend_fraction(slot));
            let Some(sent) = self.slot_bends.sent[slot]
                .filter(|sent| (sent.external, sent.channel) == (want.external, want.channel))
            else {
                continue;
            };
            if sent.position != want.position {
                self.pending_note_offs
                    .audio
                    .extend(cc_pair(want.channel, want.position));
            }
            self.slot_bends.sent[slot] = Some(want);
        }
    }

    /// Panic: every slot that can bend (any type but Off and MIDI Drum, a MIDI Inst. while its
    /// MIDI Inst. toggle is on) sends its bend again on the next queue, whatever went last, so
    /// gear that lost it hears it.
    pub(in crate::native_runner) fn resend_all_bends(&mut self) {
        for slot in 0..INSTRUMENT_COUNT {
            let instrument = &self.instruments[slot];
            let can_bend = match instrument.kind {
                InstrumentType::Midi => instrument.midi_output_channel().is_some(),
                InstrumentType::MidiDrum | InstrumentType::None => false,
                InstrumentType::Synth
                | InstrumentType::Sampler
                | InstrumentType::Fm
                | InstrumentType::Pluck
                | InstrumentType::Drum => true,
            };
            if let Some(sent) = self.slot_bends.sent[slot].as_mut().filter(|_| can_bend) {
                sent.position = u16::MAX;
                sent.share = u16::MAX;
            }
        }
    }

    /// A patch load: the Bend rows are live only, so they start at 0 again.
    pub(in crate::native_runner) fn reset_bend_rows(&mut self) {
        for slot in 0..INSTRUMENT_COUNT {
            self.reset_bend_row(slot);
        }
    }

    /// `slot`'s Bend row back at 0, after a load or when Clone or Reset replaces the slot.
    pub(in crate::native_runner) fn reset_bend_row(&mut self, slot: usize) {
        self.instruments[slot].bend_pct = 0;
        self.slot_bends.lfo[slot] = None;
        self.slot_bends.lane[slot] = None;
        self.slot_bends.row_shown[slot] = 0.0;
        self.slot_bends.row_ramp[slot] = None;
    }

    /// Panic and a patch load: the live Bend rows, the Bend lanes' tile bends and the strip come
    /// to rest too; a slot the load moved leaves its old place at center.
    pub(in crate::native_runner) fn rest_all_bends(&mut self) {
        self.reset_bend_rows();
        for slot in 0..INSTRUMENT_COUNT {
            let key = format!("instruments.{slot}.bend");
            self.menu.set_number_value_for_key(&key, 0);
            self.rebase_and_recompose_modulation_key(&key);
        }
        self.slot_bends.strip = 0.0;
        self.slot_bends.strip_glide = None;
        self.slot_bends.strip_held = None;
        self.reset_keyboard_bend(None);
    }

    /// Back to no keyboard bend: Reset All Controllers on `channel`, Notes In turning off, a
    /// Panic or a patch load. Every channel when `channel` is `None`.
    pub(in crate::native_runner) fn reset_keyboard_bend(&mut self, channel: Option<u8>) {
        for (layer, position) in self.slot_bends.keyboard.iter_mut().enumerate() {
            if channel.is_none_or(|channel| usize::from(channel) == layer) {
                *position = CENTER;
            }
        }
        self.queue_slot_bends();
    }
}
