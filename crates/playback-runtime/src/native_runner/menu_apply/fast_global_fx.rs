use super::super::json_path::{set_json_leaf, value_object_to_map};
use crate::native_menu::{global_fx_slot_children_for_key, slot_group_label, GLOBAL_FX_LABEL};
use crate::protocol::RuntimeAudioCommand;
use serde_json::Value;

use super::super::modulation::value::apply_fx_slot_type_value;
use super::super::{FxSlot, NativeRunner};
use crate::native_menu::is_valid_global_fx_slot_type;

impl NativeRunner {
    /// Shows Global FX slot `slot_index` after its type changed, as `show_fx_bus_slot_type` does
    /// a bus slot.
    pub(in crate::native_runner) fn show_global_fx_slot_type(&mut self, slot_index: usize) {
        let Some(FxSlot {
            fx_type, params, ..
        }) = self.global_fx.get(slot_index)
        else {
            return;
        };
        let slot_prefix = format!("mixer.master.slots.{slot_index}");
        let label = slot_group_label(slot_index + 1, fx_type);
        let children = global_fx_slot_children_for_key(&slot_prefix, fx_type, params, slot_index);
        self.show_fx_slot_rows(&format!("{slot_prefix}.type"), &label, &children);
        self.menu.show_shape_group_bindings(GLOBAL_FX_LABEL);
    }

    pub(super) fn fast_global_fx_param_key(
        &mut self,
        slot_index: usize,
        param_path: &str,
        key: &str,
    ) -> bool {
        let value = self.menu_value_for_audio_param(key);
        let Some(slot) = self.global_fx.get_mut(slot_index) else {
            return false;
        };
        match set_json_leaf(&mut slot.params, param_path, value) {
            Some(true) => {}
            Some(false) => return true,
            None => return false,
        }
        let (fx_type, params) = (slot.fx_type.clone(), value_object_to_map(&slot.params));
        self.mark_fast_autosave_dirty();
        if !self.rebase_and_recompose_modulation_key(key) {
            if let Some(param) =
                super::super::modulation::audio::realtime_safe_fx_param_id(param_path)
            {
                if let Some(value) = params.get(param_path).and_then(Value::as_f64) {
                    self.queue_audio_command(RuntimeAudioCommand::SetGlobalFxParam {
                        slot_index,
                        generation: 0,
                        param,
                        value: value as f32,
                    });
                }
            } else {
                self.queue_audio_command(RuntimeAudioCommand::SetGlobalFxSlot {
                    slot_index,
                    generation: 0,
                    fx_type,
                    params,
                });
            }
        }
        true
    }

    pub(super) fn fast_global_fx_type_key(&mut self, slot_index: usize, key: &str) -> bool {
        let Some(next_type) = self.menu.value_for_key(key) else {
            return false;
        };
        let Some(slot) = self.global_fx.get_mut(slot_index) else {
            return false;
        };
        let old_type = slot.fx_type.clone();
        if !apply_fx_slot_type_value(slot, Value::from(next_type), is_valid_global_fx_slot_type) {
            return true;
        }
        let (fx_type, params) = (slot.fx_type.clone(), value_object_to_map(&slot.params));
        let slot_prefix = format!("mixer.master.slots.{slot_index}");
        self.show_global_fx_slot_type(slot_index);
        self.mark_fast_autosave_dirty();
        if !self.rebase_and_recompose_modulation_key(key) {
            self.queue_audio_command(RuntimeAudioCommand::SetGlobalFxSlot {
                slot_index,
                fx_type,
                generation: 0,
                params,
            });
        }
        let new_type = Some(self.global_fx[slot_index].fx_type.clone());
        self.finish_type_switch(&format!("{slot_prefix}."), Some(&old_type), new_type);
        true
    }
}
