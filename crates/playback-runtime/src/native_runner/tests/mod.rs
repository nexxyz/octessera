use super::*;
use std::collections::BTreeMap;

mod patch_overlay;
pub(crate) use patch_overlay::{config_with, patch_with};
mod behavior_binding_memory;
mod binding_fixtures;
pub(crate) use binding_fixtures::{fx_binding, number_binding, numeric_binding, volume_binding};
mod runner_messages;
pub(crate) use runner_messages::*;
mod step_landing;
use step_landing::*;
mod outside_step_routing;
pub(super) use outside_step_routing::layer_event;
mod arp_fixtures;
pub(crate) use arp_fixtures::*;

pub(super) fn pi_audio_command_rejection(command: &RuntimeAudioCommand) -> Option<String> {
    use realtime_engine::synth::{
        validate_fm_param_path, validate_pluck_param_path, validate_sample_bank_param_path,
        validate_synth_param_path, DrumParamId,
    };
    match command {
        RuntimeAudioCommand::SetSynthParam { path, .. } => validate_synth_param_path(path).err(),
        RuntimeAudioCommand::SetFmParam { path, .. } => validate_fm_param_path(path).err(),
        RuntimeAudioCommand::SetPluckParam { path, .. } => validate_pluck_param_path(path).err(),
        RuntimeAudioCommand::SetSampleBankParam { path, .. } => {
            validate_sample_bank_param_path(path).err()
        }
        RuntimeAudioCommand::SetDrumParam { path, .. } => DrumParamId::from_path(path)
            .is_none()
            .then(|| format!("unsupported drum parameter path `{path}`")),
        _ => None,
    }
}

/// Holds Synth `slot`'s key `pitch` on the runner's keyboards, as a press from another source has.
pub(super) fn hold_key(runner: &mut NativeRunner, slot: u8, pitch: u8) {
    let mut pressed = RoutedMusicalEvents::default();
    pressed
        .keys
        .push(crate::native_runner::held_keys::KeyEvent::Press(arp_key(
            slot, pitch,
        )));
    runner.sound_keys(&mut pressed);
}

/// Maps a scanning layer's On and Hold to note on, so every lit step the line reaches sounds.
pub(super) fn scan_every_lit_step(link: &mut NativeLinkLayer) {
    link.activate.action = TriggerAction::NoteOn;
    link.stable.action = TriggerAction::NoteOn;
}

impl NativeRunner {
    /// Applies the selected row as a turn of it does: while it is edited. Without that a behavior
    /// setting compares with its own turned row and changes nothing, so its world is checked.
    pub(super) fn apply_current_menu_edit(&mut self) -> Result<(), String> {
        let key = self
            .menu
            .current_key()
            .map(str::to_string)
            .ok_or("no menu row is selected")?;
        let editing = std::mem::replace(&mut self.menu.state.editing, true);
        let applied = self.apply_or_schedule_menu_key(&key);
        self.menu.state.editing = editing;
        applied?;
        if let Some((layer, field)) = self.active_behavior_setting(&key) {
            let state = self.serialized_state_for_layer(layer)?;
            let world = platform_core::world_setting(&state, field).map(|value| {
                let text = value.as_str().map(str::to_string);
                text.unwrap_or_else(|| value.to_string())
            });
            let number = self
                .menu
                .number_for_key(&key)
                .map(|value| value.to_string());
            let shown = number.or_else(|| self.menu.value_for_key(&key));
            assert_eq!(world, shown, "{key} did not apply");
        }
        if let Some(pending) = self.pending.pending_menu_apply.as_mut() {
            pending.due_at = std::time::Instant::now();
            self.apply_due_menu_key(std::time::Instant::now())?;
        }
        Ok(())
    }

    pub(super) fn edit_menu_key(&mut self, key: &str, delta: i8) -> Result<(), String> {
        assert!(self.menu.focus_item_key(key), "{key} is not in the menu");
        self.menu.turn_key(key, delta);
        self.apply_current_menu_edit()
    }

    pub(super) fn apply_menu_key_edit(&mut self, key: &str) -> Result<(), String> {
        assert!(self.menu.focus_item_key(key), "{key} is not in the menu");
        self.apply_current_menu_edit()
    }
}

mod apply_payload_documents;
mod arp_pattern_assign;
mod arp_pool;
mod audio_menu;
mod audio_menu_direct;
mod audio_menu_naming;
mod audio_optimization;
mod audio_outputs_config;
mod audio_outputs_menu;
mod audio_restart;
mod audio_restart_follow_up;
mod audio_restart_persistence;
mod aux_auto_map;
mod aux_patch_persistence;
mod aux_turn_ends;
mod aux_view_visual;
mod basics;
mod behavior_action_effects;
mod behavior_config_history_modulation;
mod behavior_defaults;
mod behavior_link_defaults;
mod behavior_menu_defaults;
mod behavior_palette;
mod behavior_setting_edits_in_place;
mod bend_destination;
mod bend_glide;
mod bend_rest;
mod bend_strip;
mod blockout_breaks;
mod bluetooth;
mod bound_behavior_actions;
mod bound_link_rows;
mod bound_picker_names;
mod browser_and_help;
mod build_reset;
mod canonical_defaults;
mod catch_up_order;
mod click_picker_cursor;
mod config_dto;
mod config_field_partition;
mod config_persistence;
mod config_schema_validation_matrix;
mod config_snapshot;
mod config_transactions;
mod construction_defaults;
mod controls;
mod cpu_guard_system;
mod cross_source_notes;
mod default_patch_bindings;
mod delay_stamps;
mod delayed_note_off_release;
mod device_config_apply;
mod dim_sleep;
mod display_animations;
mod display_fonts;
mod display_transients;
mod drum_commands;
mod drum_input;
mod drum_model;
mod drum_routing;
mod duck_fx_ranges;
mod duplicate_menu_labels;
mod enum_binding_guards;
mod exit_deferred_flush;
mod external_resync_boundary;
mod external_tempo;
mod factory_duck_pumps;
mod factory_instrument_load;
mod factory_kit_assets;
mod factory_preset_catalog;
mod factory_sound_renders;
mod factory_sound_sanity;
mod factory_system_reset;
mod factory_timeline;
mod fast_dispatch_parity;
mod fm;
mod fm_device;
mod fn_layer_gate_colors;
mod full_screen_signal;
mod fx_slot_round_trip;
mod glide_unison;
mod grid_assign_modes;
mod grid_bright_warning;
mod happy_path;
mod hardware_test;
mod hdmi;
mod held_note_copies;
mod held_source_rows;
mod held_tiles_switch;
mod held_value_is_edit;
mod hidden_bound_rows;
mod idle_layer_ticks;
mod in_place_menu_actions;
mod in_place_menu_identity;
mod in_place_menu_rows;
mod input_events;
mod input_events_midi;
mod instrument_binding_targets;
mod instrument_fast_bindings;
mod instrument_option_sweep;
mod instruments;
mod intensity;
mod intensity_paths;
mod intensity_zero;
mod key_model;
mod key_model_note_off;
mod key_model_releases;
mod key_model_retarget;
mod key_model_scan;
mod keyboard_sustain;
mod lane_bend;
mod lane_bend_order;
mod lane_bend_stop;
mod lane_midi_reset;
mod lane_values;
mod layer_replacement;
mod layer_select_presentation;
mod layer_trigger_gate_device_replay;
mod layer_trigger_gate_release;
mod life_mapping;
mod link_and_shape_menu;
mod link_held_notes;
mod link_option_sweep;
mod looper;
mod mappable_rows;
mod mappable_voice_rows;
mod mapped_assign_clicks;
mod mapped_row_edits_hold;
mod menu_edit_dispatch;
mod menu_edit_persistence;
mod menu_key_upgrade;
mod menu_navigation;
mod menu_navigation_state;
mod menu_reachability;
mod midi_cc_delay_time;
mod midi_cc_in;
mod midi_drum;
mod midi_drum_gate_off;
mod midi_echo_loop;
mod midi_input_music_first;
mod midi_note_in;
mod midi_note_in_device_loss;
mod midi_note_in_guards;
mod midi_note_in_live;
mod midi_note_in_looper;
mod midi_note_in_pads;
mod midi_notes_thru;
mod midi_out_slots;
mod midi_pitch_bend;
mod midi_port_lists;
mod midi_port_save;
mod missed_pulses;
mod modal_releases;
mod mode_flips_in_a_step;
mod modulation;
mod modulation_behavior_targets;
mod modulation_bindings;
mod modulation_layer_replacement;
mod modulation_lfo_phase;
mod modulation_lfo_sweep;
mod modulation_runtime;
mod modulation_runtime_commands;
mod modulation_runtime_fx;
mod modulation_timeline;
mod name_edit_flow;
mod note_lifetime_fuzz;
mod note_lifetime_timeline;
mod note_mode_at_landing;
mod note_set_runtime;
mod note_sets;
mod note_stamps;
mod numeric_binding_round_trip;
mod numeric_row_bindings;
mod offered_binding_targets;
mod one_shot_gate;
mod one_shot_ratchet_spacing;
mod patch_load_silence;
mod pattern_press_edits;
mod pending_count_round_trip;
mod performance_view;
mod picker_rows;
mod play_back_finishes_edit;
mod play_fader_tiles;
mod play_faders;
mod play_fx;
mod play_fx_option_sweep;
mod play_fx_takeover;
mod play_fx_timing_mode;
mod play_held_page_leave;
mod play_lfo;
mod play_live_reset;
mod play_menu;
mod play_mix_buses;
mod play_mix_dispatch;
mod play_mix_mute;
mod play_overlay;
mod play_page_device_dispatch;
mod play_rate;
mod play_route;
mod play_tempo;
mod play_trigger_gate;
mod play_xy_latch;
mod playback_hold;
mod pluck;
mod pluck_audio;
mod pluck_device;
mod portable_patch;
mod portable_patch_samples;
mod preset_save_as_desktop;
mod press_changes;
mod press_lane_values;
mod recording;
mod remote_change_cursor;
mod restart_dialog_snapshots;
mod runtime_control;
mod runtime_transport;
mod sample_browser_store;
mod sample_favorite_save;
mod sample_loop;
mod sample_preview_indicator;
mod sample_slot_aux_turns;
mod sampler_tiles;
mod sampler_vel_levels;
mod save_failure_retries;
mod saved_copies;
mod saved_json_round_trip;
mod scan_display;
mod scan_events;
mod scan_note_offs;
mod scan_preview;
mod scan_replacement;
mod selected_menu_row;
mod send_to_midi;
mod sequencer_level_rows;
mod sequencer_levels;
mod sequencer_page_edits;
mod sequencer_transport_origin;
mod serde_wire_names;
mod setup_portal;
mod setup_portal_stop;
mod short_taps;
mod show_hold;
mod shutdown;
mod signal_view;
mod silence_fence;
mod snapshot_autosave;
mod snapshot_runtime;
mod stale_binding_targets;
mod step_drains;
mod step_past_the_menu;
mod step_rates;
mod stop_all_notes_off;
mod stop_and_pause;
mod stopped_snapshot_settings;
mod store;
mod store_result_contracts;
mod structural_draft;
mod substep_delay;
mod substep_key_release;
mod swing_timing;
mod synth_param_contract;
mod system_boot_load;
mod system_scalar_contract;
mod target_curves;
mod tempo_anchor;
mod tempo_anchor_flow;
mod tempo_lfo;
mod tempo_modulation;
mod thru_control_rest;
mod tick_phases;
mod transport_origins;
mod transport_phase_resets;
mod trigger_gates;
mod trigger_probability_note_offs;
mod twinkle;
mod type_return_landing;
mod typed_slot_memory;
mod ui_scenario;
mod usb_midi_picks;
mod usb_role_rows;
mod user_data_restore;
mod user_data_restore_rehydration;
mod user_data_transfer;
mod velocity_shaping;
mod vibrato;
mod waiting_presses;
mod wifi_switch;
mod wire_name_enum_tables;
mod xy_smoothing;

pub(crate) fn optimization_capable_runner() -> NativeRunner {
    NativeRunner::new(NativeRunnerConfig {
        audio_optimization_capacity_available: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap()
}

/// A Play FX setup exactly as written, without the defaults and clamping a patch load adds.
pub(crate) fn literal_play_fx(config: Value) -> super::play_fx::config::PlayFxConfig {
    serde_json::from_value(config).unwrap()
}

pub(crate) fn led_rgb(rgb: [u8; 3]) -> Value {
    json!({ "r": rgb[0], "g": rgb[1], "b": rgb[2] })
}

pub(crate) fn dim_rgb(rgb: [u8; 3], divisor: u8) -> [u8; 3] {
    let divisor = divisor.max(1);
    [rgb[0] / divisor, rgb[1] / divisor, rgb[2] / divisor]
}

pub(crate) fn assert_rejected_without_byte_changes(runner: &mut NativeRunner, payload: Value) {
    let before_config = serde_json::to_vec(&runner.config_payload()).unwrap();
    let before_snapshot = serde_json::to_vec(&runner.snapshot().unwrap()).unwrap();

    assert!(runner.apply_config_payload(payload).is_err());

    assert_eq!(
        serde_json::to_vec(&runner.config_payload()).unwrap(),
        before_config
    );
    assert_eq!(
        serde_json::to_vec(&runner.snapshot().unwrap()).unwrap(),
        before_snapshot
    );
}

/// `patch` under the portable patch envelope.
pub(crate) fn patch_document(mut patch: Value) -> Value {
    patch["kind"] = json!(PATCH_KIND);
    patch["schemaVersion"] = json!(CONFIG_SCHEMA_VERSION);
    patch
}

pub(crate) fn device_input(runner: &mut NativeRunner, input: Value) -> Vec<RunnerMessage> {
    runner
        .send(HostMessage::DeviceInput {
            input,
            request_snapshot: None,
        })
        .unwrap()
}

pub(crate) fn internal_pulses(runner: &mut NativeRunner, pulses: u32) -> Vec<RunnerMessage> {
    runner
        .send(HostMessage::TransportPulseStep {
            pulses,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap()
}

pub(crate) fn held(
    runner: &mut NativeRunner,
    button: &str,
    action: impl FnOnce(&mut NativeRunner),
) {
    device_input(runner, json!({ "type": button, "pressed": true }));
    action(runner);
    device_input(runner, json!({ "type": button, "pressed": false }));
}

pub(crate) fn turn_main(runner: &mut NativeRunner, delta: i32) -> Vec<RunnerMessage> {
    device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": delta, "id": "main" }),
    )
}

pub(crate) fn brain_target_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.select_layer_behavior(1, "brain").unwrap();
    runner
}

pub(crate) fn offered_bindings(
    node: &crate::native_menu::NativeMenuItem,
    out: &mut Vec<crate::native_menu::NativeParamBindingSpec>,
) {
    if let crate::native_menu::NativeMenuValue::Action(
        crate::native_menu::NativeMenuAction::SetParamBinding { binding, .. },
    ) = &node.value
    {
        out.push(binding.clone());
    }
    for child in &node.children {
        offered_bindings(child, out);
    }
}

pub(crate) fn grid_tap(runner: &mut NativeRunner, x: usize, y: usize) {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
}

pub(crate) fn confirm_current_dialog(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    runner.display.confirm_dialog.as_mut().unwrap().cursor = 1;
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }))
}

pub(crate) fn select_behavior(runner: &mut NativeRunner, behavior_id: &str) {
    runner.catch_up_menu();
    runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::SelectBehavior(
            behavior_id.into(),
        ))
        .unwrap();
}
