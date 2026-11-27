use super::drum_config::instrument_drum_configs;
use super::{
    aux_binding_configs, fx_bus_configs, instrument_auto_names, instrument_fm_configs,
    instrument_labels, instrument_midi_channels, instrument_midi_enabled, instrument_midi_velocity,
    instrument_names, instrument_note_behaviors, instrument_pan_positions,
    instrument_pluck_configs, instrument_routes, instrument_sample_amp_envs,
    instrument_sample_amp_velocity_sensitivity_pct, instrument_sample_base_velocity,
    instrument_sample_filter_envs, instrument_sample_filters, instrument_sample_follow_pitch,
    instrument_sample_follow_transpose, instrument_sample_gain_pct, instrument_sample_paths,
    instrument_sample_slots, instrument_sample_tune_semis, instrument_sample_velocity_high,
    instrument_sample_velocity_levels_enabled, instrument_sample_velocity_low,
    instrument_sample_velocity_medium, instrument_synth_configs, instrument_synth_filter_cutoffs,
    instrument_synth_filter_resonance, instrument_synth_filter_types, instrument_synth_gain_pct,
    instrument_synth_osc1_waveforms, instrument_synth_osc2_waveforms, instrument_types,
    instrument_volumes, link_layer_config, param_binding_spec_from_native, param_mod_configs,
    velocity_curve_id, NativeLinkLfoConfig, NativeRunner, Value,
};
#[cfg(test)]
use super::{device_runtime_config, portable_patch_projection, CONFIG_KIND, CONFIG_SCHEMA_VERSION};
use crate::native_menu::{NativeMenuConfig, NativeSampleBrowserConfig, NativeSampleEntryConfig};
#[cfg(test)]
use serde_json::json;

impl NativeRunner {
    pub(crate) fn menu_config(&self) -> NativeMenuConfig {
        NativeMenuConfig {
            behavior_id: self.active_behavior().id().into(),
            build_items: self.build_menu_items(),
            build_items_by_layer: self.build_menu_items_by_layer(),
            random_seed: self.random_seed,
            behavior_target_items: self.behavior_target_items(),
            dsp_config: self.dsp_config,
            layer_labels: self.layer_labels(),
            layer_names: self.layers.iter().map(|layer| layer.name.clone()).collect(),
            layer_auto_names: self.layers.iter().map(|layer| layer.auto_name).collect(),
            link_layers: self
                .layers
                .iter()
                .map(|layer| link_layer_config(&layer.link))
                .collect(),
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
            instrument_labels: instrument_labels(&self.instruments),
            instrument_names: instrument_names(&self.instruments),
            instrument_types: instrument_types(&self.instruments),
            instrument_auto_names: instrument_auto_names(&self.instruments),
            instrument_note_behaviors: instrument_note_behaviors(&self.instruments),
            instrument_routes: instrument_routes(&self.instruments),
            instrument_volumes: instrument_volumes(&self.instruments),
            instrument_pan_positions: instrument_pan_positions(&self.instruments),
            instrument_sample_slots: instrument_sample_slots(&self.instruments),
            instrument_sample_paths: instrument_sample_paths(&self.instruments),
            instrument_sample_availability: self.sample_availability.clone(),
            instrument_synth_configs: instrument_synth_configs(&self.instruments),
            instrument_fm_configs: instrument_fm_configs(&self.instruments),
            instrument_pluck_configs: instrument_pluck_configs(&self.instruments),
            instrument_drum_configs: instrument_drum_configs(&self.instruments),
            instrument_drum_selected_voices: self.drum_selected_voices.clone(),
            instrument_synth_osc1_waveforms: instrument_synth_osc1_waveforms(&self.instruments),
            instrument_synth_osc2_waveforms: instrument_synth_osc2_waveforms(&self.instruments),
            instrument_synth_filter_types: instrument_synth_filter_types(&self.instruments),
            instrument_synth_filter_cutoffs: instrument_synth_filter_cutoffs(&self.instruments),
            instrument_synth_gain_pct: instrument_synth_gain_pct(&self.instruments),
            instrument_synth_filter_resonance: instrument_synth_filter_resonance(&self.instruments),
            instrument_sample_tune_semis: instrument_sample_tune_semis(&self.instruments),
            instrument_sample_gain_pct: instrument_sample_gain_pct(&self.instruments),
            instrument_sample_base_velocity: instrument_sample_base_velocity(&self.instruments),
            instrument_sample_amp_velocity_sensitivity_pct:
                instrument_sample_amp_velocity_sensitivity_pct(&self.instruments),
            instrument_sample_velocity_levels_enabled: instrument_sample_velocity_levels_enabled(
                &self.instruments,
            ),
            instrument_sample_velocity_high: instrument_sample_velocity_high(&self.instruments),
            instrument_sample_follow_transpose: instrument_sample_follow_transpose(
                &self.instruments,
            ),
            instrument_sample_follow_pitch: instrument_sample_follow_pitch(&self.instruments),
            instrument_note_off_cuts: self
                .instruments
                .iter()
                .map(|instrument| instrument.note_off_cuts)
                .collect(),
            instrument_tile_stamps: self
                .instruments
                .iter()
                .map(|instrument| instrument.tile_stamp.menu_value())
                .collect(),
            instrument_sample_playback: self
                .instruments
                .iter()
                .map(|instrument| instrument.sample_playback[instrument.selected_sample_slot])
                .collect(),
            instrument_midi_drums: self
                .instruments
                .iter()
                .map(|instrument| instrument.midi_drum.settings)
                .collect(),
            instrument_note_gates: self
                .instruments
                .iter()
                .map(|instrument| instrument.gate)
                .collect(),
            instrument_sample_velocity_medium: instrument_sample_velocity_medium(&self.instruments),
            instrument_sample_velocity_low: instrument_sample_velocity_low(&self.instruments),
            instrument_sample_amp_envs: instrument_sample_amp_envs(&self.instruments),
            instrument_sample_filters: instrument_sample_filters(&self.instruments),
            instrument_sample_filter_envs: instrument_sample_filter_envs(&self.instruments),
            instrument_midi_enabled: instrument_midi_enabled(&self.instruments),
            instrument_midi_channels: instrument_midi_channels(&self.instruments),
            instrument_midi_velocity: instrument_midi_velocity(&self.instruments),
            fx_buses: fx_bus_configs(&self.fx_buses),
            global_fx_slots: self.global_fx_slots.clone(),
            global_fx_params: self.global_fx_params.clone(),
            sample_browser: self
                .sample_browser
                .as_ref()
                .map(|browser| NativeSampleBrowserConfig {
                    instrument_slot: browser.instrument_slot,
                    sample_slot: browser.sample_slot,
                    dir: browser.dir.clone(),
                    entries: browser
                        .entries
                        .iter()
                        .map(|entry| NativeSampleEntryConfig {
                            name: entry.name.clone(),
                            path: entry.path.clone(),
                            is_dir: entry.is_dir,
                        })
                        .collect(),
                }),
            sample_favourite_dirs: self.sample_favourite_dirs.clone(),
            sample_builtin_favourite_dirs: self.sample_builtin_favourite_dirs.clone(),
            algorithm_step_pulses: self.transport.algorithm_step_pulses,
            master_volume: self.display.ui.master_volume,
            velocity_scale_pct: self.global_sound.velocity_scale_pct,
            velocity_curve: velocity_curve_id(self.global_sound.velocity_curve).into(),
            voice_stealing_mode: self.voice_stealing_mode,
            auto_save_default: self.auto_save_default,
            rolling_backups: self.rolling_backups,
            ghost_tiles: self.display.ui.ghost_tiles,
            aux_auto_hints: self.display.ui.aux_auto_hints,
            aux_manual_hints: self.display.ui.aux_manual_hints,
            input_events_while_paused: self.input_events_while_paused,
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
            midi_clock_in_enabled: self.midi.clock_in_enabled,
            midi_respond_to_start_stop: self.midi.respond_to_start_stop,
            midi_send_instruments: self.midi.send_instruments,
            midi_notes_in: self.midi.notes_in,
            midi_notes_thru: self.midi.notes_thru,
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
            midi_outputs: super::midi_results::midi_port_rows(&self.midi_outputs),
            midi_inputs: super::midi_results::midi_port_rows(&self.midi_inputs),
            bluetooth_enabled: self.bluetooth.enabled,
            wifi_enabled: self.wifi_enabled,
            bluetooth_audio: self.bluetooth.audio,
            bluetooth_paired: self.bluetooth.paired_rows(),
            bluetooth_found: self.bluetooth.found_rows(),
            bluetooth_searching: self.bluetooth.searching,
            play_mode: self.play_mode,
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
            xy_invert_x: self.xy.invert_x,
            xy_invert_y: self.xy.invert_y,
            bpm: crate::delay_timing::visible_bpm_u16(self.transport.bpm),
            swing_a: self.transport.swing_a,
            swing_b: self.transport.swing_b,
            sync_source: self.transport.sync_source.clone(),
        }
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
        portable_patch_projection(&self.config_payload())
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
