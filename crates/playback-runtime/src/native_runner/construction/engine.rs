use super::super::*;

impl NativeRunner {
    pub(in crate::native_runner) fn build_engine(
        behavior: NativeBehavior,
        behavior_config: Value,
        interpretation_profile: InterpretationProfile,
        mapping_config: platform_core::MappingConfig,
        layer_index: usize,
    ) -> Result<NativeLayerEngine, String> {
        NativeLayerEngine::new(NativeLayerEngineConfig {
            behavior,
            behavior_config,
            interpretation_profile,
            mapping_config,
            layer_index,
            random_seed: None,
        })
    }

    pub(in crate::native_runner) fn rebuild_engine(
        &mut self,
        behavior: NativeBehavior,
    ) -> Result<(), String> {
        let behavior_id = behavior.id().to_string();
        let index = self.active_layer_index;
        let previous_id = self.active_layer().behavior_id.clone();
        let config = if behavior_id == previous_id {
            self.active_layer().behavior_config.clone()
        } else {
            self.switch_layer_behavior_config(index, &behavior_id)
        };
        self.layers[index].behavior_id = behavior_id.clone();
        if let Err(error) =
            self.replace_layer_engine_with_config(index, behavior, config.clone(), None)
        {
            self.layers[index].behavior_id = previous_id.clone();
            if behavior_id != previous_id {
                self.undo_behavior_config_switch(index, &behavior_id, config, &previous_id);
            }
            return Err(error);
        }
        self.set_layer_behavior_config(index, config);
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
}
