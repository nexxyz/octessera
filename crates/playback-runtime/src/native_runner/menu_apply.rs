use super::NativeRunner;

impl NativeRunner {
    pub(super) fn apply_behavior_selection(&mut self, behavior_id: &str) -> Result<bool, String> {
        let current_layer_behavior_id = self
            .layers
            .get(self.active_layer_index)
            .map(|layer| layer.behavior_id.clone())
            .unwrap_or_else(|| self.active_behavior().id().into());
        let behavior_changed = behavior_id != self.active_behavior().id();
        let layer_behavior_changed = behavior_id != current_layer_behavior_id;
        if !behavior_changed && !layer_behavior_changed {
            return Ok(self.sync_active_layer_auto_name(behavior_id));
        }
        let previous_behavior_id = current_layer_behavior_id;
        let behavior = platform_core::get_native_behavior(behavior_id)
            .ok_or_else(|| format!("unsupported native behavior `{behavior_id}`"))?;
        let next_config = self.switch_layer_behavior_config(self.active_layer_index, behavior_id);
        let primed_before = self.layer_primed_at_play(self.active_layer_index);
        if let Err(error) = self.replace_layer_engine_with_config(
            self.active_layer_index,
            behavior,
            next_config.clone(),
            None,
        ) {
            self.undo_behavior_config_switch(
                self.active_layer_index,
                behavior_id,
                next_config,
                &previous_behavior_id,
            );
            return Err(error);
        }
        self.follow_play_origin(self.active_layer_index, primed_before);
        if let Some(layer) = self.layers.get_mut(self.active_layer_index) {
            layer.behavior_id = behavior_id.to_string();
        }
        self.apply_behavior_link_defaults(self.active_layer_index, behavior);
        self.join_song(self.active_layer_index);
        self.sync_active_layer_auto_name(behavior_id);
        self.set_layer_behavior_config(self.active_layer_index, next_config);
        self.finish_type_switch(
            &format!("layers.{}.build.", self.active_layer_index),
            Some(&previous_behavior_id),
            Some(behavior_id.to_string()),
        );
        Ok(true)
    }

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
        let primed_before = self.layer_primed_at_play(layer_index);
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
        self.follow_play_origin(layer_index, primed_before);
        if let Some(layer) = self.layers.get_mut(layer_index) {
            layer.behavior_id = behavior_id.to_string();
        }
        self.apply_behavior_link_defaults(layer_index, behavior);
        self.join_song(layer_index);
        self.set_layer_behavior_config(layer_index, next_config);
        self.sync_layer_auto_name(layer_index, behavior_id);
        self.finish_type_switch(
            &format!("layers.{layer_index}.build."),
            Some(&current_behavior_id),
            Some(behavior_id.to_string()),
        );
        Ok(true)
    }

    pub(super) fn sync_active_layer_auto_name(&mut self, behavior_id: &str) -> bool {
        self.sync_layer_auto_name(self.active_layer_index, behavior_id)
    }

    pub(super) fn sync_layer_auto_name(&mut self, layer_index: usize, behavior_id: &str) -> bool {
        let Some(layer) = self.layers.get_mut(layer_index) else {
            return false;
        };
        layer.auto_name
            && self::fast::value_changed(
                &mut layer.name,
                super::behavior_menu::behavior_display_label(behavior_id),
            )
    }

    pub(super) fn refresh_active_mapping_config(&mut self) {
        let mapping = self.mapping_config_for_layer(self.active_layer_index);
        self.active_engine_mut().set_mapping_config(mapping);
    }

    pub(super) fn refresh_active_interpretation_profile(&mut self) {
        let profile = self.interpretation_profile_for_layer(self.active_layer_index);
        self.active_engine_mut().set_interpretation_profile(profile);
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
