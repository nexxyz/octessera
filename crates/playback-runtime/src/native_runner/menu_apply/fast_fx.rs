use super::super::play_fx::config::PlayFxConfig;
use super::super::NativeRunner;
use super::fast_values::parse_indexed_key;
use crate::native_menu::FX_BUSES_LABEL;

impl NativeRunner {
    pub(super) fn fast_play_fx_type_key(&mut self, key: &str) -> bool {
        let before = self.play_fx_selected.clone();
        let Some(fx_type) = self.menu.value_for_key(key) else {
            return false;
        };
        let target = self
            .menu
            .value_for_key("play.fx.target")
            .unwrap_or_else(|| before.target_key.clone());
        self.play_fx_selected =
            PlayFxConfig::sanitized(&fx_type, &target, |key| before.params.get(key).copied());
        if self.play_fx_selected != before {
            self.menu.show_play_fx_rows(&self.menu_config());
            self.menu.keep_focus_on_key(key);
            self.mark_fast_autosave_dirty();
            if self.play_fx_selected.fx_type != before.fx_type {
                self.rebase_modulation_keys_under("play.fx.params.");
            }
        }
        true
    }

    pub(super) fn fast_play_fx_value_key(&mut self, key: &str) -> bool {
        if self.apply_play_fx_menu_state() {
            if let Some(param) = key.strip_prefix("play.fx.params.") {
                self.update_held_play_fx_param(param);
            }
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        true
    }

    pub(in crate::native_runner) fn apply_deferred_menu_key_fast(&mut self, key: &str) -> bool {
        if self.apply_deferred_text_key(key) {
            return true;
        }
        if key == super::super::apply_payload::FACTORY_LOAD_KEY {
            if let Err(error) = self.apply_factory_payload() {
                eprintln!("factory patch load rejected: {error}");
                self.show_toast("Factory load rejected");
            }
            return true;
        }
        if key == "play.fx.type" {
            if self.apply_play_fx_menu_state() {
                self.mark_config_dirty();
            }
            return true;
        }
        if let Some(rest) = key.strip_prefix("mixer.buses.") {
            let Some((bus_index, rest)) = parse_indexed_key(rest) else {
                return false;
            };
            let slot_index = match rest {
                "slot1.type" => 0,
                "slot2.type" => 1,
                "slot3.type" => 2,
                _ => return false,
            };
            return self.fast_fx_bus_type_key(bus_index, slot_index, key);
        }
        if let Some(rest) = key.strip_prefix("mixer.master.slots.") {
            let Some((slot_index, rest)) = parse_indexed_key(rest) else {
                return false;
            };
            if rest == "type" {
                return self.fast_global_fx_type_key(slot_index, key);
            }
        }
        false
    }

    fn apply_deferred_text_key(&mut self, key: &str) -> bool {
        if key == "system.draftName" {
            let Some(name) = self.menu.value_for_key(key) else {
                return false;
            };
            if self.patch_store.preset_draft_name != name {
                self.patch_store.preset_draft_name = name;
                self.mark_config_dirty();
            }
            return true;
        }
        if let Some(rest) = key.strip_prefix("layers.") {
            let Some((index, suffix)) = parse_indexed_key(rest) else {
                return false;
            };
            if suffix != "name" {
                return false;
            }
            let Some(name) = self.menu.value_for_key(key) else {
                return false;
            };
            let mut changed = false;
            let mut previous_label = None;
            if let Some(layer) = self.layers.get_mut(index) {
                if layer.name != name {
                    previous_label = Some(format!("L{}: {}", index + 1, layer.name));
                    layer.name = name;
                    changed = true;
                    layer.auto_name = false;
                }
            }
            if changed {
                self.update_layer_menu_label(index, previous_label.as_deref());
                self.menu
                    .set_bool_value_for_key(&format!("layers.{index}.autoName"), false);
                self.mark_config_dirty();
            }
            return true;
        }
        if let Some(rest) = key.strip_prefix("instruments.") {
            let Some((index, suffix)) = parse_indexed_key(rest) else {
                return false;
            };
            if suffix != "name" {
                return false;
            }
            let Some(name) = self.menu.value_for_key(key) else {
                return false;
            };
            let Some(instrument) = self.instruments.get_mut(index) else {
                return false;
            };
            let changed = instrument.name != name;
            if changed {
                instrument.name = name;
                instrument.auto_name = false;
                self.show_instrument_identity_rows(index);
                self.mark_config_dirty();
            }
            return true;
        }
        if let Some(rest) = key.strip_prefix("mixer.buses.") {
            let Some((index, suffix)) = parse_indexed_key(rest) else {
                return false;
            };
            if suffix != "name" {
                return false;
            }
            let Some(name) = self.menu.value_for_key(key) else {
                return false;
            };
            let Some(bus) = self.fx_buses.get_mut(index) else {
                return false;
            };
            let changed = bus.name != name;
            if changed {
                bus.name = name;
                bus.auto_name = false;
                self.show_fx_bus_name(index);
                self.menu
                    .set_bool_value_for_key(&format!("mixer.buses.{index}.autoName"), false);
                self.menu.show_shape_group_bindings(FX_BUSES_LABEL);
                self.mark_config_dirty();
            }
            return true;
        }
        false
    }
}
