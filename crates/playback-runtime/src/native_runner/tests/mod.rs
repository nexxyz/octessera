use super::*;
use std::collections::BTreeMap;

mod binding_fixtures;
pub(crate) use binding_fixtures::{fx_binding, number_binding, numeric_binding, volume_binding};
mod runner_messages;
pub(crate) use runner_messages::*;
mod step_landing;
use step_landing::*;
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

/// What `layer`'s On (`Activate`) or Off (`Deactivate`) of tile `x`, `y` sends between steps: the
/// event its row maps, routed through its Link outside a step, its Delay and Retrig included.
pub(super) fn layer_event(
    runner: &mut NativeRunner,
    layer: usize,
    (x, y): (usize, usize),
    kind: platform_core::TileTriggerKind,
) -> Vec<RunnerMessage> {
    let profile = runner.interpretation_profile_for_layer(layer);
    let intent = platform_core::TileTriggerIntent {
        x,
        y,
        degree: platform_core::compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, &profile),
        kind,
    };
    let mapping = runner.mapping_config_for_layer(layer);
    let mapped = platform_core::map_intents_to_musical_events(&[intent], &mapping);
    let event_intents = mapped
        .event_intents
        .into_iter()
        .map(Some)
        .collect::<Vec<_>>();
    runner
        .routed_outside_step_messages(layer, mapped.events, &event_intents)
        .unwrap()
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
    pub(super) fn apply_current_menu_edit(&mut self) -> Result<(), String> {
        let key = self
            .menu
            .current_key()
            .map(str::to_string)
            .ok_or("no menu row is selected")?;
        self.apply_or_schedule_menu_key(&key)?;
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

    /// Routes events through layer `layer_index`'s Link outside a step, which production never
    /// does: after the drain waiting for the layer, their Delay and Retrig taking the rest of its
    /// step, and what lands at once through its Arp now. Composes only production routing pieces.
    pub(super) fn route_outside_step(
        &mut self,
        layer_index: usize,
        input: algorithm::LinkRoutingInput<'_>,
    ) -> Result<RoutedMusicalEvents, String> {
        let span = self.layer_rest_of_step(layer_index);
        let mut landed = self.take_layer_drain(layer_index);
        landed.extend(self.route_events_before_arp(layer_index, input, span)?);
        Ok(self.play_through_arp(layer_index, landed, self.arp_now()))
    }

    /// The messages of `events` routed through layer `layer_index`'s Link by
    /// `route_outside_step`, without a press's modulation, pending note-offs or snapshot.
    pub(super) fn routed_outside_step_messages(
        &mut self,
        layer_index: usize,
        events: Vec<platform_core::MusicalEvent>,
        event_intents: &[Option<platform_core::TileTriggerIntent>],
    ) -> Result<Vec<RunnerMessage>, String> {
        let transpose_offset = self.play_transpose_offset_for_layer(layer_index);
        let routed = self.route_outside_step(
            layer_index,
            algorithm::LinkRoutingInput {
                events,
                event_intents,
                transpose_offset,
            },
        )?;
        self.messages_with_routed_events(routed)
    }
}

mod apply_payload_documents;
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
mod aux_view_visual;
mod basics;
mod behavior_link_defaults;
mod behavior_menu_defaults;
mod behavior_palette;
mod blockout_breaks;
mod bluetooth;
mod bound_behavior_actions;
mod browser_and_help;
mod canonical_defaults;
mod catch_up_order;
mod config_dto;
mod config_field_partition;
mod config_persistence;
mod config_schema_validation_matrix;
mod config_snapshot;
mod config_transactions;
mod construction_defaults;
mod controls;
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
mod enum_binding_guards;
mod exit_deferred_flush;
mod external_resync_boundary;
mod external_tempo;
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
mod grid_assign_modes;
mod happy_path;
mod hardware_test;
mod hdmi;
mod held_note_copies;
mod held_source_rows;
mod held_tiles_switch;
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
mod key_model;
mod key_model_note_off;
mod key_model_releases;
mod key_model_retarget;
mod key_model_scan;
mod layer_replacement;
mod layer_select_presentation;
mod layer_trigger_gate_device_replay;
mod layer_trigger_gate_release;
mod life_mapping;
mod link_and_shape_menu;
mod link_held_notes;
mod link_option_sweep;
mod looper;
mod menu_edit_dispatch;
mod menu_key_upgrade;
mod menu_navigation;
mod menu_navigation_state;
mod midi_cc_in;
mod midi_drum;
mod midi_drum_gate_off;
mod midi_echo_loop;
mod midi_input_music_first;
mod midi_note_in;
mod midi_note_in_guards;
mod midi_note_in_live;
mod midi_note_in_looper;
mod midi_notes_thru;
mod midi_port_save;
mod missed_pulses;
mod modal_releases;
mod modulation;
mod modulation_behavior_targets;
mod modulation_bindings;
mod modulation_layer_replacement;
mod modulation_lfo_phase;
mod modulation_lfo_sweep;
mod modulation_runtime;
mod modulation_runtime_commands;
mod modulation_runtime_fx;
mod name_edit_flow;
mod note_lifetime_fuzz;
mod note_lifetime_timeline;
mod note_mode_at_landing;
mod note_set_runtime;
mod note_sets;
mod note_stamps;
mod numeric_binding_round_trip;
mod numeric_row_bindings;
mod one_shot_gate;
mod one_shot_ratchet_spacing;
mod performance_view;
mod picker_rows;
mod play_fader_tiles;
mod play_faders;
mod play_fx;
mod play_fx_option_sweep;
mod play_fx_takeover;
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
mod pluck;
mod pluck_audio;
mod pluck_device;
mod portable_patch;
mod portable_patch_samples;
mod preset_save_as_desktop;
mod press_changes;
mod recording;
mod restart_dialog_snapshots;
mod runtime_control;
mod runtime_transport;
mod sample_browser_store;
mod sample_favorite_save;
mod sample_loop;
mod sample_preview_indicator;
mod sampler_tiles;
mod save_failure_retries;
mod saved_json_round_trip;
mod scan_display;
mod scan_events;
mod scan_note_offs;
mod scan_preview;
mod scan_replacement;
mod selected_menu_row;
mod send_to_midi;
mod sequencer_transport_origin;
mod serde_wire_names;
mod setup_portal;
mod setup_portal_stop;
mod short_taps;
mod show_hold;
mod shutdown;
mod signal_view;
mod snapshot_autosave;
mod snapshot_runtime;
mod stale_binding_targets;
mod step_drains;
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
mod system_scalar_contract;
mod tempo_lfo;
mod tempo_modulation;
mod tick_phases;
mod transport_origins;
mod transport_phase_resets;
mod trigger_gates;
mod trigger_probability_note_offs;
mod twinkle;
mod ui_scenario;
mod usb_role_rows;
mod user_data_restore;
mod user_data_restore_rehydration;
mod user_data_transfer;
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

/// The runner's whole config with `overlay` merged over it, as one complete versioned payload.
/// A layer the overlay gives another behavior keeps no saved state or config of the old one.
pub(crate) fn config_with(runner: &NativeRunner, overlay: Value) -> Value {
    let mut payload = merge_values(&runner.config_payload(), &overlay);
    let layers = overlay["runtimeConfig"]["layers"].as_array().cloned();
    for (index, layer) in layers.into_iter().flatten().enumerate() {
        let build = &layer["build"];
        if build.get("behaviorId").is_none() {
            continue;
        }
        let saved = &mut payload["runtimeConfig"]["layers"][index]["build"];
        for key in ["savedState", "behaviorConfig"] {
            if build.get(key).is_none() {
                saved.as_object_mut().unwrap().remove(key);
            }
        }
    }
    payload
}

/// The runner's own patch with `overlay` written over it, as the complete patch document a
/// load takes.
pub(crate) fn patch_with(runner: &NativeRunner, overlay: Value) -> Value {
    portable_patch_projection(&config_with(runner, overlay)).unwrap()
}

/// `overlay` written over `base`: objects key by key, arrays index by index. Tests only: a
/// patch load never merges.
fn merge_values(base: &Value, overlay: &Value) -> Value {
    match (base, overlay) {
        (Value::Object(base), Value::Object(overlay)) => {
            let mut merged = base.clone();
            for (key, value) in overlay {
                let next = merged
                    .get(key)
                    .map(|current| merge_values(current, value))
                    .unwrap_or_else(|| value.clone());
                merged.insert(key.clone(), next);
            }
            Value::Object(merged)
        }
        (Value::Array(base), Value::Array(overlay)) => {
            let mut merged = base.clone();
            for (index, value) in overlay.iter().enumerate() {
                match merged.get(index) {
                    Some(current) => merged[index] = merge_values(current, value),
                    None => merged.push(value.clone()),
                }
            }
            Value::Array(merged)
        }
        (_, overlay) => overlay.clone(),
    }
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
    runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::SelectBehavior(
            behavior_id.into(),
        ))
        .unwrap();
}
