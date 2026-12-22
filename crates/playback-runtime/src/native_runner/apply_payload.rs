use super::grid_assign::GridAssign;
use super::play_fx::config::PlayFxConfig;
use super::NativeHdmiMode;
use super::{
    prepare_config_payload, ConfigDto, ConfigurationRuntimePlan, NativePlayFxAssignment,
    NativeRunner, NativeRunnerConfig, PlayConfigDto, PlayFxDto, PreparedConfigPayload,
    RuntimeConfigDto, Value, GRID_HEIGHT,
};

/// A full config replaces the System too and keeps the transport, Transpose, held gestures and
/// the menu's assign mode; a patch keeps this runner's System, which it carries as a config, and
/// ends all of them as Stop does. Both end the live Play state (mutes, bypass, the XY latch, the
/// Tap history).
#[derive(Clone, Copy)]
enum LoadKind<'a> {
    FullConfig,
    Patch(&'a ConfigDto),
}

impl NativeRunner {
    /// A patch load stops playback as Stop does and panics external MIDI: the panic is what ends
    /// the external notes, since the loaded patch keeps no key of the old one to release.
    fn stop_for_patch_load(&mut self) {
        if !self.auto_save_default {
            self.forget_shown_save_failure(&crate::RuntimeOperation::StoreSaveDefault);
        }
        self.stop_cutting_every_sound();
        let panic = self.midi_panic_effect();
        self.outbox.push_platform_effect(panic);
    }

    /// For a preset, saved copy or default patch load whose payload prepares cleanly: ends every held and
    /// queued note now and returns the note-offs, so the host can send them before the
    /// candidate runner's build stalls the runtime. A payload that would be refused drains nothing.
    pub fn drain_before_config_load(
        &mut self,
        message: &crate::HostMessage,
    ) -> Vec<crate::RunnerMessage> {
        let crate::HostMessage::RuntimeResult { result } = message else {
            return Vec::new();
        };
        let (request_id, revision) = match result {
            crate::RuntimeStoreResult::Identified {
                request_id,
                revision,
                ..
            } => (Some(request_id.as_str()), *revision),
            _ => (None, None),
        };
        let mut result = result;
        while let crate::RuntimeStoreResult::Identified { result: inner, .. } = result {
            result = inner;
        }
        let prepares = match result {
            crate::RuntimeStoreResult::LoadPresetResult {
                payload: Some(payload),
                ..
            }
            | crate::RuntimeStoreResult::LoadSavedCopyResult {
                payload: Some(payload),
                ..
            } => self.prepare_patch_load(payload).is_ok(),
            crate::RuntimeStoreResult::LoadDefaultResult {
                payload: Some(payload),
            } => {
                let dropped_by_restore = self.routes_restore_patch_result(request_id, revision)
                    && !self.would_accept_restore_patch_request(request_id, revision);
                !dropped_by_restore && self.prepare_patch_load(payload).is_ok()
            }
            _ => false,
        };
        let mut messages = Vec::new();
        if prepares {
            self.drain_all_layer_notes();
            self.append_pending_transpose_note_offs(&mut messages);
        }
        messages
    }

    /// The Factory load's first half: with a payload that prepares, stops the transport and ends
    /// every note now and leaves the build for the next deferred pass; otherwise it is refused.
    pub(super) fn begin_factory_load(&mut self) {
        let prepared =
            super::factory_patch_document().and_then(|patch| self.prepare_patch_load(&patch));
        if let Err(error) = prepared {
            eprintln!("factory patch load rejected: {error}");
            self.show_toast("Factory load rejected");
            return;
        }
        self.transport.transport = crate::protocol::RuntimeTransportState::Stopped;
        self.reset_transport_position();
        self.pending.factory_load_due_at = Some(
            std::time::Instant::now()
                + std::time::Duration::from_millis(super::DEFERRED_MENU_APPLY_MS),
        );
    }

    pub fn apply_config_payload(&mut self, payload: Value) -> Result<(), String> {
        let prepared = prepare_config_payload(payload, &self.config_payload())?;
        self.apply_prepared_payload(&prepared, LoadKind::FullConfig)
    }

    pub(super) fn apply_patch_payload_preserving_device(
        &mut self,
        payload: Value,
    ) -> Result<(), String> {
        let (prepared, system) = self.take_prepared_patch_load(payload)?;
        self.apply_prepared_payload(&prepared, LoadKind::Patch(&system_envelope(&system)?))?;
        self.stop_for_patch_load();
        Ok(())
    }

    fn apply_prepared_payload(
        &mut self,
        prepared: &PreparedConfigPayload,
        kind: LoadKind<'_>,
    ) -> Result<(), String> {
        let before = self.configuration_aggregate();
        let candidate = self.build_transaction_candidate(prepared, kind)?;
        let held_play_fx = match kind {
            LoadKind::FullConfig => Vec::new(),
            LoadKind::Patch(_) => std::mem::take(&mut self.active_play_fx),
        };
        let plan = before.resolve_plan(
            &candidate.configuration_aggregate(),
            self.audio_revisions.revision,
        );
        let source_revision = prepared.source_revision;
        let audio_reloaded = plan.full_revision().is_some();
        self.commit_transaction_candidate(candidate, source_revision, plan)?;
        if audio_reloaded {
            self.audio_revisions.patch_loads += 1;
        }
        self.play_live.timed_bpm = None;
        self.retime_note_timed();
        self.transport.tempo_snap_due = true;
        for held in held_play_fx {
            self.queue_audio_command(crate::protocol::RuntimeAudioCommand::MomentaryFxStop {
                id: held.voice_id,
                epoch: 0,
            });
        }
        if audio_reloaded {
            self.rearm_audio_overload_notice_with_engine_change();
        } else {
            self.rearm_audio_overload_notice();
        }
        self.close_missing_samples_once_none_left();
        self.present_lenient_load();
        Ok(())
    }

    /// A fresh runner with this runner's device and UI state, seeded with nothing of the config
    /// in use but, for a patch, its System; then loaded with the prepared config, which its
    /// preparation checked is complete. A full-config load keeps the live play and transport
    /// state.
    fn build_transaction_candidate(
        &self,
        prepared: &PreparedConfigPayload,
        kind: LoadKind<'_>,
    ) -> Result<NativeRunner, String> {
        let mut candidate = NativeRunner::new_without_system_baseline(NativeRunnerConfig {
            sample_builtin_favourite_dirs: self.sample_builtin_favourite_dirs.clone(),
            ..NativeRunnerConfig::default()
        })?;
        candidate.copy_non_config_state_from(self);
        if let LoadKind::Patch(system) = kind {
            candidate.pending.pending_menu_apply = None;
            candidate.pending.pending_aux_turn_toast = None;
            candidate.pending.tile_hits.clear();
            candidate.sample_browser = None;
            candidate.apply_config_payload_unchecked(true, system)?;
        }
        candidate.pending.lenient_load_fields.clear();
        candidate.outbox = self.outbox.clone();
        candidate.copy_ui_runtime_state_from(self);
        let full_config = matches!(kind, LoadKind::FullConfig);
        if full_config {
            candidate.copy_live_runtime_state_from(self);
            candidate.copy_transport_runtime_state_from(self);
        }
        candidate.apply_config_payload_unchecked(full_config, &prepared.envelope)?;
        candidate.audio_io.validate_audio_outputs()?;
        candidate.audio_io.validate_usb_data_role()?;
        if !full_config {
            return Ok(candidate);
        }
        for (candidate_lfo, source_lfo) in candidate.link_lfos.iter_mut().zip(&self.link_lfos) {
            let preserve_phase = candidate_lfo.target.as_ref().map(|target| &target.key)
                == source_lfo.target.as_ref().map(|target| &target.key);
            candidate_lfo.phase_pulses = if preserve_phase {
                source_lfo.phase_pulses
                    % crate::timing_units::lfo_period_pulses(&candidate_lfo.period).max(1)
            } else {
                0
            };
        }
        Ok(candidate)
    }

    fn copy_non_config_state_from(&mut self, source: &NativeRunner) {
        self.display = source.display.clone();
        self.pending = source.pending.clone();
        self.restart_settings = source.restart_settings.clone();
        self.outbox = source.outbox.clone();
        self.midi_outputs = source.midi_outputs.clone();
        self.midi_inputs = source.midi_inputs.clone();
        self.midi_status = source.midi_status.clone();
        self.midi_port_reports = source.midi_port_reports;
        self.patch_store = source.patch_store.clone();
        self.sample_browser = source.sample_browser.clone();
        self.audio_revisions = source.audio_revisions.clone();
        self.audio_io = source.audio_io;
        self.playback_hold = source.playback_hold.clone();
    }

    /// What every load keeps: the drum voice the menu shows and the external clock's measured
    /// tempo.
    fn copy_ui_runtime_state_from(&mut self, source: &NativeRunner) {
        self.drum_selected_voices = source.drum_selected_voices.clone();
        self.play_live.external_clock = source.play_live.external_clock.clone();
    }

    /// What a full-config apply keeps and a patch load ends: held gestures and Play FX, Transpose,
    /// the menu's assign mode, and the notes still to end.
    fn copy_live_runtime_state_from(&mut self, source: &NativeRunner) {
        self.grid_assign = source
            .grid_assign
            .clone()
            .filter(|assign| !matches!(assign, GridAssign::PlayFx(_) | GridAssign::FaderTiles));
        self.xy.touch = source.xy.touch.clone();
        self.xy.x_glide = source.xy.x_glide.clone();
        self.xy.y_glide = source.xy.y_glide.clone();
        self.active_play_fx = source.active_play_fx.clone();
        self.displaced_play_fx = source.displaced_play_fx.clone();
        for (layer, source) in self.layers.iter_mut().zip(&source.layers) {
            layer.trigger_gate_restore_mode = source.trigger_gate_restore_mode;
        }
        self.transpose = source.transpose.clone();
        self.pending_note_offs = source.pending_note_offs.clone();
    }

    /// The transport a full-config apply keeps, its sync source with it so a sync change forgets
    /// the measured tempo as a menu edit does.
    fn copy_transport_runtime_state_from(&mut self, source: &NativeRunner) {
        self.set_sync_source(source.transport.sync_source.clone());
        self.transport.transport = source.transport.transport.clone();
        self.transport.pending_resync = source.transport.pending_resync;
        self.transport.current_ppqn_pulse = source.transport.current_ppqn_pulse;
        self.transport.swung_ppqn_pulse = source.transport.swung_ppqn_pulse;
        self.transport.applied_swing = source.transport.applied_swing;
        self.transport.swing_before = source.transport.swing_before;
        self.transport.layer_ticks = source.transport.layer_ticks.clone();
        self.transport.layer_pulse_accumulators = source.transport.layer_pulse_accumulators.clone();
        self.transport.layer_counted_steps = source.transport.layer_counted_steps;
    }

    fn commit_transaction_candidate(
        &mut self,
        mut candidate: NativeRunner,
        source_revision: Option<u64>,
        plan: ConfigurationRuntimePlan,
    ) -> Result<(), String> {
        let ended_live = std::mem::take(&mut self.play_live);
        self.drain_all_layer_notes();
        self.release_thru_controls();
        candidate.pending_note_offs = self.pending_note_offs.clone();
        candidate.held_keys = std::mem::take(&mut self.held_keys);
        candidate.preserve_sample_availability_from(self);
        let focused_key = self.menu.current_key().map(str::to_owned);
        if self.menu.is_built() {
            self.menu = crate::native_menu::NativeMenuModel::unbuilt();
            candidate.rebuild_menu();
        }
        candidate.config_revision = self.config_revision;
        candidate.audio_revisions = self.audio_revisions.clone();
        candidate.commit_configuration_runtime_plan(&plan);
        let bend_glide_ms = candidate.slot_bends.glide_ms;
        candidate.slot_bends = self.slot_bends.clone();
        candidate.slot_bends.glide_ms = bend_glide_ms;
        *self = candidate;
        self.rest_all_bends();
        self.pending.factory_load_due_at = None;
        if let Some(key) = focused_key {
            self.menu.focus_item_key(&key);
        }
        self.commit_loaded_revision(source_revision);
        if let Err(error) = self.process_modulation_step(false) {
            self.show_modulation_unavailable(&error);
        }
        self.restore_after_live_play(&ended_live);
        Ok(())
    }

    fn commit_loaded_revision(&mut self, source_revision: Option<u64>) {
        if let Some(source_revision) = source_revision {
            self.config_revision = self.config_revision.max(source_revision);
        }
        self.pending.pending_save_revision = None;
        self.mark_config_clean();
    }

    fn apply_config_payload_unchecked(
        &mut self,
        apply_device: bool,
        envelope: &ConfigDto,
    ) -> Result<(), String> {
        self.clear_all_link_arp_state();
        let typed = envelope.typed_runtime_config()?;
        let runtime_value = typed.applied_value()?;
        let runtime = &runtime_value;
        let desired_active_layer_index = typed
            .active_layer_index
            .map_or(self.active_layer_index, |index| {
                index.min(GRID_HEIGHT.saturating_sub(1))
            });
        self.switch_active_engine(desired_active_layer_index)?;
        self.apply_layers_payload(&typed)?;
        self.apply_play_and_xy_payload(&typed, runtime);
        self.apply_instruments_payload(typed.instruments.as_deref().unwrap_or_default());
        if apply_device {
            self.apply_runtime_ui_and_sound_payload(&typed)?;
        } else {
            self.apply_patch_runtime_payload(&typed)?;
        }
        self.resample_xy_runtime_sources();
        self.apply_hdmi_payload(&typed);
        self.apply_bluetooth_payload(runtime);
        if let Some(enabled) = typed.wifi.as_ref().and_then(|wifi| wifi.enabled) {
            self.wifi_enabled = enabled;
        }
        self.apply_sample_browser_favourites_payload(&typed);
        self.refresh_active_mapping_config();
        self.refresh_active_interpretation_profile();
        self.restart_random_streams();
        self.menu.state = Default::default();
        Ok(())
    }

    pub(super) fn apply_hdmi_payload(&mut self, runtime: &RuntimeConfigDto) {
        let Some(hdmi) = &runtime.hdmi else {
            return;
        };
        if let Some(mode) = &hdmi.mode {
            self.display.hdmi.mode =
                NativeHdmiMode::from_wire_name(mode).unwrap_or(NativeHdmiMode::Terminal);
        }
        if let Some(show_gridlines) = hdmi.show_gridlines {
            self.display.hdmi.show_gridlines = show_gridlines;
        }
        if let Some(cycle_measures) = hdmi.cycle_measures {
            if let Ok(cycle_measures) = u8::try_from(cycle_measures.clamp(1, 64)) {
                self.display.hdmi.cycle_measures = cycle_measures;
            }
        }
    }

    pub(super) fn apply_play_fx_payload(&mut self, play_fx: &PlayFxDto) {
        let config = |config: Option<&PlayConfigDto>| {
            config.map_or_else(PlayFxConfig::default, PlayFxConfig::from_dto)
        };
        (self.play_fx_selected, self.play_fx_memory) = play_fx
            .selected
            .as_ref()
            .map(PlayFxConfig::selected_from_dto)
            .unwrap_or_default();
        self.play_fx_assignments = play_fx
            .assignments
            .iter()
            .flatten()
            .filter_map(|assignment| {
                let (x, y) = (assignment.x?, assignment.y?);
                (x < super::GRID_WIDTH && y < GRID_HEIGHT).then(|| NativePlayFxAssignment {
                    x,
                    y,
                    config: config(assignment.config.as_ref()),
                })
            })
            .collect();
        if matches!(self.grid_assign, Some(GridAssign::PlayFx(_))) {
            self.grid_assign = None;
        }
        self.active_layer_index = self.active_layer_index.min(GRID_HEIGHT.saturating_sub(1));
    }

    pub(super) fn apply_sample_browser_favourites_payload(&mut self, runtime: &RuntimeConfigDto) {
        self.sample_favourite_dirs = runtime.sample_favourite_dirs.clone().unwrap_or_default();
    }
}

pub(super) mod instrument_values;
mod layers;
mod mixer_values;
pub(super) use mixer_values::GlobalFxSlots;
mod runtime;

/// A System document as a config of its own, the seed of a patch load's candidate.
fn system_envelope(system: &Value) -> Result<ConfigDto, String> {
    ConfigDto::decode(&serde_json::json!({
        "kind": super::CONFIG_KIND,
        "schemaVersion": super::CONFIG_SCHEMA_VERSION,
        "runtimeConfig": system["runtimeConfig"],
    }))
}
