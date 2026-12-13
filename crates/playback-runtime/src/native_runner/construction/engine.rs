use super::super::*;

impl NativeRunner {
    pub(in crate::native_runner) fn build_engine(
        behavior: NativeBehavior,
        behavior_config: Value,
        interpretation_profile: InterpretationProfile,
        mapping_config: platform_core::MappingConfig,
        global_sound: GlobalSoundConfig,
        layer_index: usize,
    ) -> Result<NativeLayerEngine, String> {
        NativeLayerEngine::new(NativeLayerEngineConfig {
            behavior,
            behavior_config,
            interpretation_profile,
            mapping_config,
            global_sound,
            layer_index,
            random_seed: None,
        })
    }

    pub(in crate::native_runner) fn rebuild_engine(
        &mut self,
        behavior: NativeBehavior,
    ) -> Result<(), String> {
        let behavior_id = behavior.id().to_string();
        let config = if behavior_id == self.active_behavior().id() {
            self.active_layer().behavior_config.clone()
        } else {
            self.remembered_layer_behavior_config(self.active_layer_index, &behavior_id)
        };
        if let Some(layer) = self.layers.get_mut(self.active_layer_index) {
            layer.behavior_id = behavior_id.clone();
        }
        self.replace_layer_engine_with_config(
            self.active_layer_index,
            behavior,
            config.clone(),
            None,
        )?;
        self.set_layer_behavior_config(self.active_layer_index, &behavior_id, config);
        Ok(())
    }

    pub(in crate::native_runner) fn reset_transport_position(&mut self) {
        self.drain_all_layer_notes();
        self.rewind_transport();
    }

    /// Play from Stopped, an external Start and a resync rewind as a reset does, but the keys
    /// still under the fingers or down on a keyboard stay down, so the Arp goes on playing them.
    pub(in crate::native_runner) fn rewind_keeping_live_keys(&mut self) {
        self.drain_all_but_live_keys();
        self.rewind_transport();
    }

    fn rewind_transport(&mut self) {
        self.clear_lfo_audio();
        self.transport.pending_resync = false;
        self.transport.awaiting_external_downbeat = false;
        self.play_live.rate_resyncs = [false; GRID_HEIGHT];
        self.transport.current_ppqn_pulse = 0;
        self.transport.swung_ppqn_pulse = 0;
        self.transport.applied_swing = self.swing();
        self.transport.swing_before = (0, self.transport.applied_swing);
        self.transport.layer_ticks.fill(0);
        let now = self.display.transients.now();
        self.display.transients.reset(now);
        self.reset_global_lfo_phases();
        self.restart_random_streams();
        for layer in &mut self.layers {
            layer.engine.reset_transport_phase();
        }
        for layer_index in 0..self.layers.len() {
            self.sync_sequencer_page_rows(layer_index);
        }
        self.transport.layer_pulse_accumulators.fill(0);
        self.transport.layer_counted_steps = [0; LAYER_COUNT];
    }

    pub(in crate::native_runner) fn sync_engine_runtime_config(&mut self) {
        #[cfg(test)]
        {
            self.engine_runtime_sync_calls = self.engine_runtime_sync_calls.saturating_add(1);
        }
        for layer in &mut self.layers {
            layer.engine.set_global_sound(self.global_sound.clone());
        }
    }
}
