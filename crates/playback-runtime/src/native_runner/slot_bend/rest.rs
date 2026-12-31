//! Bends coming to rest: Panic, a patch load, Reset, Clone and a Bend lane switched off put a
//! slot's bend back where it starts, Stop takes an internal slot's lane bend back to its own bend,
//! Panic sends every bend again for gear that lost it, and gear on MIDI out has every bend go to center
//! or come again as MIDI Out moves to another port.

use super::bend_wire::cc_pair;
use super::{takes_bend, wanted_bend, SlotBends, CENTER};
use crate::native_runner::NativeRunner;
use platform_core::{MusicalEvent, INSTRUMENT_COUNT};

impl SlotBends {
    /// Sends every bend off center gear hears, a MIDI Inst.'s and Send MIDI's copies on the `copied`
    /// channels, to it again (`held`), or takes it to center.
    pub(in crate::native_runner) fn play_on_gear(
        &self,
        copied: u16,
        held: bool,
        out: &mut Vec<MusicalEvent>,
    ) {
        for sent in self.sent.iter().flatten() {
            if sent.share != CENTER && (sent.external || copied >> sent.channel & 1 == 1) {
                let position = if held { sent.share } else { CENTER };
                out.extend(cc_pair(sent.channel, position));
            }
        }
    }
}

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

    /// Panic: every slot that can bend sends its bend again on the next queue, whatever went last, so
    /// gear that lost it hears it.
    pub(in crate::native_runner) fn resend_all_bends(&mut self) {
        for slot in 0..INSTRUMENT_COUNT {
            let can_bend = takes_bend(&self.instruments[slot]);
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
