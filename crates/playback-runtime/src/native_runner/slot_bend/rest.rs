//! Bends coming to rest: Panic, a patch load, Reset, Clone and a Bend lane switched off put a
//! slot's bend back where it starts, Stop takes an internal slot's lane bend back to its own bend,
//! and Panic sends every bend again for gear that lost it.

use super::bend_wire::{cc_pair_on, send_bend};
use super::{wanted_bend, CENTER};
use crate::native_runner::NativeRunner;
use platform_core::INSTRUMENT_COUNT;
use realtime_engine::synth::{MIRROR_BEND_LSB, MIRROR_BEND_MSB};

impl NativeRunner {
    /// A Bend lane switched off: `slot` goes back to its own bend.
    pub(in crate::native_runner) fn forget_lane_bend(&mut self, slot: usize) {
        self.slot_bends.lane[slot] = None;
        self.queue_slot_bends();
    }

    /// Stop: every internal slot drops its Link Bend lane's tile bend, and its engine slot and
    /// Send MIDI's copy go back to its own bend; a MIDI Inst. keeps its lane bend. Like Panic,
    /// the bend goes again even when it matches what was sent, as Stop drops engine events still
    /// waiting to play.
    pub(in crate::native_runner) fn rest_internal_lane_bends(&mut self) {
        let mut rested = false;
        for slot in 0..INSTRUMENT_COUNT {
            let (_, internal) = wanted_bend(&self.instruments, slot, 0.0);
            if !internal || self.slot_bends.lane[slot].take().is_none() {
                continue;
            }
            if let Some(sent) = self.slot_bends.sent[slot].as_mut() {
                sent.position = u16::MAX;
                sent.share = u16::MAX;
            }
            rested = true;
        }
        if rested {
            self.queue_slot_bends();
        }
    }

    /// Panic: every slot that can bend (any type but Off and MIDI Drum, a MIDI Inst. while its
    /// MIDI Inst. toggle is on) sends its bend again on the next queue, whatever went last, so
    /// gear that lost it hears it.
    pub(in crate::native_runner) fn resend_all_bends(&mut self) {
        for slot in 0..INSTRUMENT_COUNT {
            let instrument = &self.instruments[slot];
            let can_bend = instrument.kind.can_bend()
                && (!instrument.kind.is_midi() || instrument.midi_output_channel().is_some());
            if let Some(sent) = self.slot_bends.sent[slot].as_mut().filter(|_| can_bend) {
                sent.position = u16::MAX;
                sent.share = u16::MAX;
            }
        }
    }

    /// MIDI Out moves to another port: every bend on it, a MIDI Inst.'s and Send MIDI's copies, goes
    /// to center first, and so does every filter a lane moved. The bends themselves stay, so the next
    /// queue bends the new gear.
    pub(in crate::native_runner) fn rest_old_midi_out(&mut self) {
        self.center_filters_on_old_midi_out();
        let out = &mut self.pending_note_offs;
        for sent in self.slot_bends.sent.iter_mut().flatten() {
            if sent.share == CENTER {
                continue;
            }
            sent.share = CENTER;
            if sent.external {
                sent.position = CENTER;
                send_bend(*sent, false, &mut out.audio, &mut out.midi);
            } else {
                let copy = cc_pair_on(sent.channel, CENTER, MIRROR_BEND_MSB, MIRROR_BEND_LSB);
                out.audio.extend(copy);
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

    /// Panic and a patch load: the live Bend rows, the Bend lanes' tile bends, the strip and the
    /// wheels come to rest too; a slot the load moved leaves its old place at center.
    pub(in crate::native_runner) fn rest_all_bends(&mut self) {
        self.reset_bend_rows();
        for slot in 0..INSTRUMENT_COUNT {
            let key = format!("instruments.{slot}.bend");
            self.show_value(&key, &0.into());
            self.rebase_and_recompose_modulation_key(&key);
        }
        self.rest_bend_strip();
        self.rest_wheels(None);
    }
}
