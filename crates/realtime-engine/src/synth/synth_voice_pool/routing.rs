use super::super::pluck_string::PluckRings;
use super::super::runtime_state::Voice;
use super::super::types::SYNTH_VOICE_LANE_CAPACITY;
use super::SynthVoicePool;

impl SynthVoicePool {
    /// Moves the home voices and their `rings` into the empty routing bank.
    pub(in crate::synth) fn take_routing_bank_into(
        &mut self,
        rings: &mut PluckRings,
        bank: &mut Box<[Voice; SYNTH_VOICE_LANE_CAPACITY]>,
        bank_rings: &mut PluckRings,
    ) -> bool {
        if rings.iter().any(Option::is_none)
            || bank_rings.iter().any(Option::is_some)
            || !self.take_lanes_into(bank)
        {
            return false;
        }
        std::mem::swap(rings, bank_rings);
        true
    }

    /// Moves the routing bank's voices and rings home.
    pub(in crate::synth) fn install_routing_bank(
        &mut self,
        rings: &mut PluckRings,
        bank: &mut Box<[Voice; SYNTH_VOICE_LANE_CAPACITY]>,
        bank_rings: &mut PluckRings,
    ) -> bool {
        if bank_rings.iter().any(Option::is_none)
            || rings.iter().any(Option::is_some)
            || !self.install_lanes_from(bank)
        {
            return false;
        }
        std::mem::swap(rings, bank_rings);
        true
    }
}
