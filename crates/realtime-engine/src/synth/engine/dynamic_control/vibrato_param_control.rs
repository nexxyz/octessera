use super::super::*;
use crate::synth::scalar_param::{ScalarMutation, VibratoParamId};

impl SynthEngine {
    /// Sets the slot's Vibrato, whatever its instrument; sounding voices follow it from their next
    /// block, each with its own LFO.
    pub fn set_vibrato_param(
        &mut self,
        instrument_slot: usize,
        id: VibratoParamId,
        value: f32,
    ) -> ScalarMutation {
        if self.routing_tree_rejects_control_mutation() {
            return ScalarMutation::Rejected;
        }
        match self.mods.get_mut(instrument_slot) {
            Some(mods) => mods.vibrato.set(id, value),
            None => ScalarMutation::Rejected,
        }
    }
}
