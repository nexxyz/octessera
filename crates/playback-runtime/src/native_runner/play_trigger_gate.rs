use super::{NativeRunner, TriggerProbabilityMode};

impl NativeRunner {
    pub(super) fn apply_trigger_gate_mode_to_all_layers(&mut self, mode: TriggerProbabilityMode) {
        for layer_index in 0..self.layers.len() {
            if !self.layer_is_empty(layer_index) {
                self.apply_trigger_gate_mode_to_layer(layer_index, mode);
            }
        }
    }

    /// A gate that closes remembers the mode it left for Shift+Fn to reopen, and ends the layer's
    /// notes and clears what its Arp holds, but for the Notes In keys.
    pub(super) fn apply_trigger_gate_mode_to_layer(
        &mut self,
        layer_index: usize,
        mode: TriggerProbabilityMode,
    ) {
        let Some(layer) = self.layers.get_mut(layer_index) else {
            return;
        };
        let closes = mode == TriggerProbabilityMode::Zero
            && layer.link.trigger_probability_mode != TriggerProbabilityMode::Zero;
        if closes {
            layer.trigger_gate_restore_mode = Some(layer.link.trigger_probability_mode);
        } else if mode != TriggerProbabilityMode::Zero {
            layer.trigger_gate_restore_mode = None;
        }
        layer.link.trigger_probability_mode = mode;
        self.menu.set_enum_value_for_key(
            &format!("layers.{layer_index}.link.triggerProbabilityMode"),
            mode.wire_name(),
        );
        if closes {
            self.drain_layer_for_closed_gate(layer_index, self.layer_target_slots(layer_index));
        }
    }
}
