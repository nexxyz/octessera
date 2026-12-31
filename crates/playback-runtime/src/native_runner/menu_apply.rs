use super::sound_listening::{listen_to_key, ListenTo};
use super::{NativeRunner, ScanMode};

impl NativeRunner {
    pub(super) fn apply_layer_behavior_selection(
        &mut self,
        layer_index: usize,
        behavior_id: &str,
    ) -> Result<bool, String> {
        let current_behavior_id = self
            .layers
            .get(layer_index)
            .map(|layer| layer.behavior_id.clone())
            .unwrap_or_else(|| "none".into());
        if behavior_id == current_behavior_id {
            return Ok(self.sync_layer_auto_name(layer_index, behavior_id));
        }
        let behavior = platform_core::get_native_behavior(behavior_id)
            .ok_or_else(|| format!("unsupported native behavior `{behavior_id}`"))?;
        let next_config = self.switch_layer_behavior_config(layer_index, behavior_id);
        if let Err(error) =
            self.replace_layer_engine_with_config(layer_index, behavior, next_config.clone(), None)
        {
            self.undo_behavior_config_switch(
                layer_index,
                behavior_id,
                next_config,
                &current_behavior_id,
            );
            return Err(error);
        }
        if let Some(layer) = self.layers.get_mut(layer_index) {
            layer.behavior_id = behavior_id.to_string();
            layer.listen_to = ListenTo::start_of(behavior);
        }
        self.apply_behavior_link_defaults(layer_index, behavior);
        self.let_go_of_picked_rows(layer_index);
        self.set_layer_behavior_config(layer_index, next_config);
        self.count_layer_in_time(layer_index);
        self.sync_layer_auto_name(layer_index, behavior_id);
        self.finish_type_switch(
            &format!("layers.{layer_index}.build."),
            Some(&current_behavior_id),
            Some(behavior_id.to_string()),
        );
        Ok(true)
    }

    /// Every row picking a behavior sets is an edit of it: a control resting on one lets go until
    /// it moves again, so nothing puts its old value back over the pick.
    fn let_go_of_picked_rows(&mut self, layer_index: usize) {
        let mut rows = vec!["scanMode", "scanDirection", "notePreview"];
        if self.layers[layer_index].link.scan_mode == ScanMode::Scanning {
            rows.push("scanAxis");
        }
        self.rebase_and_recompose_modulation_key(&listen_to_key(layer_index));
        for row in rows {
            self.rebase_and_recompose_modulation_key(&format!("layers.{layer_index}.link.{row}"));
        }
    }

    fn sync_layer_auto_name(&mut self, layer_index: usize, behavior_id: &str) -> bool {
        let Some(layer) = self.layers.get_mut(layer_index) else {
            return false;
        };
        layer.auto_name
            && self::fast::value_changed(
                &mut layer.name,
                super::behavior_menu::behavior_display_label(behavior_id),
            )
    }
}

pub(super) mod fast;
mod fast_audio;
mod fast_auto_names;
mod fast_behavior;
mod fast_bindings;
mod fast_cpu_guard;
mod fast_fx;
pub(super) mod fast_fx_bus;
mod fast_global_fx;
pub(super) mod fast_instruments;
mod fast_layers;
mod fast_link;
pub(super) use fast_link::rescaled_lfo_phase;
mod fast_play;
mod fast_runtime;
mod fast_structural;
mod fast_usb;
pub(super) mod fast_values;
mod instrument_midi;
mod instrument_sampler;
mod instrument_synth;
mod link_fx;
mod structural;
