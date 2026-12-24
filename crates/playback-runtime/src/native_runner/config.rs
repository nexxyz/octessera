use super::{
    aux_binding_configs, param_binding_spec_from_native, param_mod_configs, velocity_curve_id,
    NativeLinkLfoConfig, NativeRunner, Value,
};
#[cfg(test)]
use super::{device_runtime_config, portable_patch_projection, CONFIG_KIND, CONFIG_SCHEMA_VERSION};
use crate::native_menu::{NativeMenuConfig, NativeMenuModel};
#[cfg(test)]
use serde_json::json;

impl NativeRunner {
    pub(crate) fn menu_config(&self) -> NativeMenuConfig<'_> {
        NativeMenuConfig {
            build_items: self.build_menu_items(),
            build_items_by_layer: self.build_menu_items_by_layer(),
            random_seed: self.random_seed,
            behavior_target_items: self.behavior_target_items(),
            dsp_config: self.dsp_config,
            layer_labels: self.layer_labels(),
            link_layers: self.layers.iter().map(|layer| &layer.link).collect(),
            active_layer_index: self.active_layer_index,
            link_lfos: self.link_lfos.clone().map(|lfo| NativeLinkLfoConfig {
                enabled: lfo.enabled,
                target: lfo.target.as_ref().map(param_binding_spec_from_native),
                period: lfo.period,
                depth_pct: lfo.depth_pct,
            }),
            midi_cc_mappings: self.midi_cc_mappings.clone().map(|mapping| {
                crate::native_menu::NativeMidiCcConfig {
                    cc: mapping.cc,
                    channel: mapping.channel,
                    target: mapping.target.as_ref().map(param_binding_spec_from_native),
                }
            }),
            faders: self.faders.menu_config(),
            param_mods: param_mod_configs(&self.layers),
            xy_x_binding: self
                .xy
                .x_binding
                .as_ref()
                .map(param_binding_spec_from_native),
            xy_y_binding: self
                .xy
                .y_binding
                .as_ref()
                .map(param_binding_spec_from_native),
            aux_auto_map_enabled: self.aux_auto_map_enabled,
            aux_priority: self.aux_priority,
            aux_bindings: aux_binding_configs(&self.aux_bindings),
            shift_aux_bindings: aux_binding_configs(&self.shift_aux_bindings),
            instrument_labels: self
                .instruments
                .iter()
                .enumerate()
                .map(|(index, instrument)| format!("I{}: {}", index + 1, instrument.name))
                .collect(),
            instruments: &self.instruments,
            instrument_sample_availability: &self.sample_availability,
            instrument_drum_selected_voices: &self.drum_selected_voices,
            fx_buses: &self.fx_buses,
            global_fx_slots: &self.global_fx_slots,
            global_fx_params: &self.global_fx_params,
            sample_browser: self.sample_browser.as_ref(),
            sample_favourite_dirs: &self.sample_favourite_dirs,
            sample_builtin_favourite_dirs: &self.sample_builtin_favourite_dirs,
            master_volume: self.display.ui.master_volume,
            velocity_scale_pct: self.global_sound.velocity_scale_pct,
            velocity_curve: velocity_curve_id(self.global_sound.velocity_curve).into(),
            voice_stealing_mode: self.voice_stealing_mode,
            auto_save_default: self.auto_save_default,
            rolling_backups: self.rolling_backups,
            ghost_tiles: self.display.ui.ghost_tiles,
            aux_auto_hints: self.display.ui.aux_auto_hints,
            aux_manual_hints: self.display.ui.aux_manual_hints,
            numeric_display_mode: self.display.ui.numeric_display_mode.clone(),
            main_font: self.display.ui.main_font.clone(),
            small_font: self.display.ui.small_font.clone(),
            home_visual: self.display.ui.home_visual.clone(),
            perf_view_on_back: self.display.ui.perf_view_on_back,
            perf_view_at_boot: self.display.ui.perf_view_at_boot,
            screen_sleep_seconds: self.display.ui.screen_sleep_seconds,
            dim_timer_seconds: self.display.ui.dim_timer_seconds,
            grid_brightness: self.display.ui.grid_brightness,
            display_brightness: self.display.ui.display_brightness,
            button_brightness: self.display.ui.button_brightness,
            midi_active: self.midi.enabled,
            midi_clock_out_enabled: self.midi.clock_out_enabled,
            midi_respond_to_start_stop: self.midi.respond_to_start_stop,
            midi_send_instruments: self.midi.send_instruments,
            midi_notes_in: self.midi.notes_in,
            midi_notes_thru: self.midi.notes_thru,
            midi_notes_in_transpose: self.midi.notes_in_transpose,
            audio_outputs: self.audio_io.audio_outputs,
            board: self.audio_io.jack_audio_required,
            audio_optimization: self.audio_io.audio_optimization,
            audio_optimization_capacity_available: self
                .audio_io
                .audio_optimization_capacity_available,
            usb_data_role: self.audio_io.usb_data_role,
            usb_data_role_available: self.audio_io.usb_data_role_available,
            usb_midi_out_enabled: self.audio_io.usb_midi_out_enabled,
            recording_max_minutes: self.audio_io.recording_max_minutes,
            hdmi_mode: self.display.hdmi.mode,
            hdmi_show_gridlines: self.display.hdmi.show_gridlines,
            hdmi_cycle_measures: self.display.hdmi.cycle_measures,
            preset_names: self.patch_store.preset_names.clone(),
            preset_draft_name: self.patch_store.preset_draft_name.clone(),
            preset_rename_source: self.patch_store.preset_rename_source.clone(),
            midi_outputs: super::midi_results::midi_port_rows(
                &self.midi_outputs,
                self.midi.output_id.as_deref(),
            ),
            midi_inputs: super::midi_results::midi_port_rows(
                &self.midi_inputs,
                self.midi.input_id.as_deref(),
            ),
            bluetooth_enabled: self.bluetooth.enabled,
            wifi_enabled: self.wifi_enabled,
            bluetooth_audio: self.bluetooth.audio,
            bluetooth_paired: self.bluetooth.paired_rows(),
            bluetooth_found: self.bluetooth.found_rows(),
            bluetooth_searching: self.bluetooth.searching,
            play_fx_type: self.play_fx_selected.fx_type.clone(),
            play_fx_target: self.play_fx_selected.target_key.clone(),
            play_fx_params: self
                .play_fx_selected
                .params
                .iter()
                .map(|(key, value)| (key.clone(), Value::from(*value)))
                .collect(),
            xy_release: self.xy.release.clone(),
            xy_smoothing_ms: self.xy.smoothing_ms,
            bend_glide_ms: self.slot_bends.glide_ms,
            xy_invert_x: self.xy.invert_x,
            xy_invert_y: self.xy.invert_y,
            bpm: crate::delay_timing::visible_bpm_u16(self.transport.bpm),
            swing_a: self.transport.swing_a,
            swing_b: self.transport.swing_b,
            sync_source: self.transport.sync_source.clone(),
        }
    }

    /// Runs `apply` on the menu with a config that borrows the rest of the runner's state.
    pub(crate) fn with_menu_config<R>(
        &mut self,
        apply: impl FnOnce(&mut NativeMenuModel, &NativeMenuConfig<'_>) -> R,
    ) -> R {
        let mut menu = std::mem::replace(&mut self.menu, NativeMenuModel::unbuilt());
        let result = apply(&mut menu, &self.menu_config());
        self.menu = menu;
        result
    }

    pub(crate) fn rebuild_menu(&mut self) {
        self.pending.menu.clear();
        self.with_menu_config(|menu, config| menu.rebuild(config));
        self.show_bound_pickers();
    }

    pub(super) fn config_payload(&self) -> Value {
        let snapshot = self.capture_config_snapshot();
        #[cfg(test)]
        self.behavior_state_serialization_calls.set(
            self.behavior_state_serialization_calls
                .get()
                .saturating_add(snapshot.serializable_behavior_state_count()),
        );
        snapshot.into_payload()
    }

    #[cfg(test)]
    pub(super) fn patch_payload(&self) -> Result<Value, String> {
        let mut patch = portable_patch_projection(&self.config_payload())?;
        super::typed_slot_documents::trim_inactive_type_blocks(&mut patch);
        Ok(patch)
    }

    #[cfg(test)]
    pub(super) fn device_config_payload(&self) -> Result<Value, String> {
        let runtime = device_runtime_config(self.config_payload()["runtimeConfig"].clone())?;
        Ok(json!({
            "kind": CONFIG_KIND,
            "schemaVersion": CONFIG_SCHEMA_VERSION,
            "revision": self.config_revision,
            "runtimeConfig": runtime,
        }))
    }
}
