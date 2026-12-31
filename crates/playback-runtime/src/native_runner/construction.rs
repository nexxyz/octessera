use self::seed::NativeRunnerConstructionSeed;
use super::*;
use std::sync::Arc;

impl NativeRunner {
    pub fn new(config: NativeRunnerConfig) -> Result<Self, String> {
        let mut runner = Self::new_with_unbuilt_menu(config)?;
        runner.rebuild_menu();
        Ok(runner)
    }

    /// Builds the menu after the startup System and Patch loads have been applied.
    pub fn finish_startup_load(&mut self) {
        if !self.menu.is_built() {
            self.rebuild_menu();
        }
    }

    /// Startup and configuration transactions build the menu once, after loading.
    pub fn new_with_unbuilt_menu(config: NativeRunnerConfig) -> Result<Self, String> {
        #[cfg(test)]
        {
            // Made by the first patch to load, it would draw in the middle of that test's sequence.
            super::patch_completeness::fresh_template()?;
            super::random_streams::restart_test_unseeded_seeds();
        }
        super::aux_auto_map::layout_file::aux_layouts();
        let mut runner = Self::new_without_system_baseline(config)?;
        let documents = super::split_system_patch_documents(&runner.config_payload())?;
        runner.restart_settings = RestartSettingsState::new(documents.system.clone());
        runner.pending.system_persistence.saved_baseline = Some(Arc::new(documents.system));
        Ok(runner)
    }

    /// A configuration transaction's candidate takes its system baseline from the runner it replaces.
    pub(super) fn new_without_system_baseline(config: NativeRunnerConfig) -> Result<Self, String> {
        if !config
            .audio_optimization
            .is_supported(config.audio_optimization_capacity_available)
        {
            return Err("audio optimization capacity is unavailable".into());
        }
        let behavior = platform_core::get_native_behavior(&config.behavior_id)
            .ok_or_else(|| format!("unsupported native behavior `{}`", config.behavior_id))?;
        let ui = NativeUiState::default();
        let now = Instant::now();
        let seed = NativeRunnerConstructionSeed::new(&config, ui, now);
        let mut layers = Vec::with_capacity(LAYER_COUNT);
        for index in 0..LAYER_COUNT {
            let engine = Self::build_engine(
                behavior,
                config.behavior_config.clone(),
                config.interpretation_profile.clone(),
                index,
            )?;
            layers.push(NativeLayer::new(
                index,
                behavior.id(),
                config.behavior_config.clone(),
                engine,
            ));
        }
        let mut runner = Self {
            base_interpretation_profile: config.interpretation_profile,
            dsp_config: seed.dsp_config,
            audio_io: seed.audio_io,
            transport: NativeTransportState::new(
                seed.bpm,
                (seed.swing_a, seed.swing_b),
                seed.sync_source.clone(),
                seed.algorithm_step_pulses,
            ),
            delayed_link_events: vec![Vec::new(); LAYER_COUNT],
            link_routings: 0,
            link_arp: Default::default(),
            display: NativeDisplayState::new(seed.ui, seed.now, seed.hdmi),
            sound_listening: Default::default(),
            midi: Default::default(),
            patch_store: patch_store::NativePatchStore::new(seed.preset_names),
            outbox: NativeRunnerOutbox::default(),
            midi_outputs: seed.midi_outputs,
            midi_inputs: seed.midi_inputs,
            midi_status: None,
            audio_out: Vec::new(),
            midi_port_reports: Default::default(),
            bluetooth: Default::default(),
            wifi_enabled: true,
            voice_stealing_mode: seed.voice_stealing_mode,
            play_mode: seed.play_mode,
            active_play_mode: ActivePlayMode::None,
            drum_selected_voices: vec![0; INSTRUMENT_COUNT],
            play_fx_selected: seed.play_fx_selected,
            grid_assign: None,
            play_fx_assignments: vec![],
            active_play_fx: Vec::new(),
            displaced_play_fx: Vec::new(),
            xy: NativeXyState {
                touch: NativeXyTouch::default(),
                release: seed.xy_release,
                smoothing_ms: seed.xy_smoothing_ms,
                invert_x: seed.xy_invert_x,
                invert_y: seed.xy_invert_y,
                x_glide: None,
                y_glide: None,
                x_binding: seed.xy_x_binding,
                y_binding: seed.xy_y_binding,
            },
            aux_auto_map_enabled: seed.aux_auto_map_enabled,
            aux_priority: seed.aux_priority,
            play_live: Default::default(),
            launch_at: super::launch::DEFAULT_LAUNCH_AT,
            transpose: Default::default(),
            held_keys: Default::default(),
            pending_note_offs: Default::default(),
            layers,
            listen_to: [super::sound_listening::ListenTo::start_of(behavior); LAYER_COUNT],
            random_seed: super::random_streams::DEFAULT_RANDOM_SEED,
            seeded_link_streams: super::random_streams::LinkStreams::seeded(
                super::random_streams::DEFAULT_RANDOM_SEED,
            ),
            unseeded_link_streams: super::random_streams::LinkStreams::unseeded(),
            unseeded_build_seeds: super::random_streams::unseeded_build_seeds(),
            link_lfos: seed.link_lfos,
            midi_cc_mappings: super::midi_cc_in::default_midi_cc_mappings(),
            midi_cc_learn: None,
            slot_bends: Default::default(),
            slot_filters: Default::default(),
            played_bends: Default::default(),
            live_keys: Vec::with_capacity(16),
            tile_holders: Default::default(),
            faders: Default::default(),
            modulation_process: ModulationProcessState::default(),
            aux_bindings: seed.aux_bindings,
            shift_aux_bindings: seed.shift_aux_bindings,
            active_layer_index: seed.active_layer_index,
            instruments: seed.instruments,
            fx_buses: seed.fx_buses,
            global_fx_slots: seed.global_fx_slots,
            global_fx_params: seed.global_fx_params,
            global_fx_memory: vec![Default::default(); platform_core::GLOBAL_FX_SLOT_COUNT],
            play_fx_memory: Default::default(),
            sample_browser: None,
            sample_availability: seed.sample_availability,
            sample_builtin_favourite_dirs: seed.sample_builtin_favourite_dirs,
            sample_favourite_dirs: seed.sample_favourite_dirs,
            menu: NativeMenuModel::unbuilt(),
            auto_save_default: seed.auto_save_default,
            rolling_backups: seed.rolling_backups,
            config_dirty: false,
            config_revision: 0,
            dirty_revision: None,
            audio_revisions: Default::default(),
            pending: NativePendingState {
                external_autosave_deferred: config.host_saves_patches,
                ..NativePendingState::default()
            },
            prepared_patch_load: None,
            playback_hold: Default::default(),
            restart_settings: RestartSettingsState::default(),
            #[cfg(test)]
            behavior_state_serialization_calls: Cell::new(0),
            #[cfg(test)]
            layer_behavior_rebuilds: 0,
            #[cfg(test)]
            fast_autosave_marks: 0,
            #[cfg(test)]
            modulation_process_calls: 0,
            #[cfg(test)]
            test_layer_drains: Vec::new(),
            #[cfg(test)]
            test_queued_releases: Vec::new(),
            #[cfg(test)]
            layer_link_refreshes: 0,
            #[cfg(any(test, feature = "test-support"))]
            test_snapshot_failure: Cell::new(false),
        };
        runner.seed_visible_state()?;
        runner.refresh_all_layer_links();
        runner.sync_layer_random_seeds();
        Ok(runner)
    }
}

pub(super) mod deferred;
mod engine;
pub(super) mod seed;
