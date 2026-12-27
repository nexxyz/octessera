use super::super::*;

impl NativeRunner {
    pub(in crate::native_runner) fn build_engine(
        behavior: NativeBehavior,
        behavior_config: Value,
        interpretation_profile: InterpretationProfile,
        layer_index: usize,
    ) -> Result<NativeLayerEngine, String> {
        NativeLayerEngine::new(NativeLayerEngineConfig {
            behavior,
            behavior_config,
            interpretation_profile,
            mapping_config: platform_core::default_mapping_config(),
            layer_index,
            random_seed: None,
        })
    }

    pub(in crate::native_runner) fn reset_transport_position(&mut self) {
        self.drain_all_layer_notes();
        self.rewind_transport();
        for layer in &mut self.layers {
            layer.engine.forget_presses_ahead();
        }
    }

    /// Play from Stopped, an external Start and a resync rewind as a reset does, but the keys
    /// still under the fingers or down on a keyboard stay down, so the Arp goes on playing them,
    /// a Looper press that sounded live ahead of step 0 is not played again there, and a Keys
    /// tap still waiting for its step plays on the first one.
    pub(in crate::native_runner) fn rewind_keeping_live_keys(&mut self) {
        self.drain_all_but_live_keys();
        self.rewind_transport();
    }

    fn rewind_transport(&mut self) {
        for index in 0..self.layers.len() {
            self.take_up_waiting_step_rate(index);
            self.take_up_waiting_scan(index);
        }
        self.clear_lfo_audio();
        self.transport.pending_resync = false;
        self.transport.awaiting_external_downbeat = false;
        self.play_live.rate_resyncs = [false; GRID_HEIGHT];
        self.transport.current_ppqn_pulse = 0;
        self.transport.tempo_snap_due = true;
        self.transport.swung_ppqn_pulse = 0;
        self.transport.applied_swing = self.swing();
        self.transport.swing_before = (0, self.transport.applied_swing);
        self.transport.layer_ticks.fill(0);
        self.transport.layer_origins = Default::default();
        let now = self.display.transients.now();
        self.display.transients.reset(now);
        self.reset_global_lfo_phases();
        self.restart_random_streams();
        for layer in &mut self.layers {
            layer.engine.reset_transport_phase();
        }
        for layer_index in 0..self.layers.len() {
            self.sync_page_rows(layer_index);
        }
        self.transport.layer_pulse_accumulators.fill(0);
        self.transport.layer_counted_steps = [0; LAYER_COUNT];
    }
}
