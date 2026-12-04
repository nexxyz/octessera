use super::super::types::INSTRUMENT_SLOT_COUNT;
use super::{PooledVoice, VoicePool};

impl<V: PooledVoice, const LANES: usize> VoicePool<V, LANES> {
    /// Swaps the home voices into the empty routing `bank` and leaves no lane owned.
    pub(in crate::synth) fn take_lanes_into(&mut self, bank: &mut Box<[V; LANES]>) -> bool {
        if !self.home
            || bank.iter().any(V::is_active)
            || !routing_bank_is_valid(self.voices.as_slice())
        {
            return false;
        }
        std::mem::swap(&mut self.voices, bank);
        self.home = false;
        self.reset_lane_ownership();
        true
    }

    /// Swaps the routing `bank` home, leaving it the empty lanes, and gives every active lane to
    /// its slot. It refuses only before swapping, so a caller can move per-lane state after it.
    pub(in crate::synth) fn install_lanes_from(&mut self, bank: &mut Box<[V; LANES]>) -> bool {
        if self.home || !routing_bank_is_valid(bank.as_slice()) {
            return false;
        }
        std::mem::swap(&mut self.voices, bank);
        self.home = true;
        self.reset_lane_ownership();
        for lane in 0..LANES {
            let (active, slot) = (
                self.voices[lane].is_active(),
                self.voices[lane].instrument_slot(),
            );
            if active {
                let assigned = self.assign_lane(lane, slot);
                debug_assert!(assigned, "a valid bank lane always fits its slot");
            }
        }
        true
    }
}

fn routing_bank_is_valid<V: PooledVoice>(bank: &[V]) -> bool {
    bank.iter()
        .all(|voice| !voice.is_active() || voice.instrument_slot() < INSTRUMENT_SLOT_COUNT)
}
