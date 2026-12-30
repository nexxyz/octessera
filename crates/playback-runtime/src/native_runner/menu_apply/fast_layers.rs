use crate::timing_units::note_unit_to_pulses;

use super::super::NativeRunner;

impl NativeRunner {
    pub(super) fn apply_layer_menu_key_fast(&mut self, key: &str) -> Option<bool> {
        let rest = key.strip_prefix("layers.")?;
        let (index, suffix) = super::fast_values::parse_indexed_key(rest)?;
        match suffix {
            "algorithmStep" => Some(self.fast_layer_algorithm_step_key(index, key)),
            "build.listenTo" => {
                let name = self.menu.value_for_key(key)?;
                if self.set_listen_to(index, &name) {
                    self.rebase_and_recompose_modulation_key(key);
                    self.mark_fast_autosave_dirty();
                }
                Some(true)
            }
            "autoName" => Some(self.fast_layer_auto_name_key(index, key)),
            _ => None,
        }
    }

    fn fast_layer_algorithm_step_key(&mut self, index: usize, key: &str) -> bool {
        let Some(value) = self.menu.value_for_key(key) else {
            return false;
        };
        if self.set_layer_step_rate_pulses(index, note_unit_to_pulses(&value)) {
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        true
    }

    fn fast_layer_auto_name_key(&mut self, index: usize, key: &str) -> bool {
        let Some(auto_name) = self.menu.value_for_key(key).map(|value| value == "true") else {
            return false;
        };
        let Some(layer) = self.layers.get_mut(index) else {
            return false;
        };
        let mut changed = false;
        if layer.auto_name != auto_name {
            layer.auto_name = auto_name;
            changed = true;
        }
        if auto_name {
            let previous_label = format!("L{}: {}", index + 1, layer.name);
            let label = super::super::behavior_menu::behavior_display_label(&layer.behavior_id);
            if super::fast::value_changed(&mut layer.name, label) {
                changed = true;
                self.update_layer_menu_label(index, Some(&previous_label));
            }
        }
        if changed {
            self.mark_fast_autosave_dirty();
        }
        true
    }
}
