use super::*;

impl SynthEngine {
    /// An engine with CPU Guard Auto starting at the Raspberry's Latency loads.
    pub fn new(sample_rate: u32) -> Self {
        Self::with_auto_start_loads(sample_rate, AutoStartLoads::RASPBERRY_LATENCY)
    }

    /// An engine whose CPU Guard Auto starts at the loads the board's audio profile sets for its
    /// Perf. Mode.
    pub fn with_auto_start_loads(sample_rate: u32, auto_start_loads: AutoStartLoads) -> Self {
        let default = default_synth_config();
        let default_render = SynthVoiceRenderConfig::from_config(default);
        Self {
            sample_rate,
            sample_clock: 0,
            idle_frames: 0,
            slot_kind: [InstrumentKind::Synth; INSTRUMENT_SLOT_COUNT],
            instruments: [default; INSTRUMENT_SLOT_COUNT],
            drum_voices: [DrumConfig::default().voices; INSTRUMENT_SLOT_COUNT],
            synth_render_configs: [default_render; INSTRUMENT_SLOT_COUNT],
            synth_render_revisions: [0; INSTRUMENT_SLOT_COUNT],
            sample_banks: vec![SampleBankConfig::default(); INSTRUMENT_SLOT_COUNT],
            mods: [InstrumentMod::new(); INSTRUMENT_SLOT_COUNT],
            voicing: Default::default(),
            next_unison_group: 0,
            synth_voice_pool: SynthVoicePool::new(),
            synth_voice_rings: crate::synth::pluck_string::new_pluck_rings(),
            sample_voice_pool: SampleVoicePool::new(),
            active_synth_slots: [false; INSTRUMENT_SLOT_COUNT],
            active_sample_slots: [false; INSTRUMENT_SLOT_COUNT],
            preview_sample_voices: std::array::from_fn(|_| None),
            preview_sample_orders: [0; PREVIEW_AUDITION_SLOTS],
            preview_sample_next_order: 0,
            pending_render_retired: RetiredAudioState::default(),
            render_plan: RenderPlan::new(),
            slot_route: [0; INSTRUMENT_SLOT_COUNT],
            slot_pan_pos: [DEFAULT_PAN_POSITIONS / 2; INSTRUMENT_SLOT_COUNT],
            slot_pan_gains: [pan_gains(DEFAULT_PAN_POSITIONS / 2, DEFAULT_PAN_POSITIONS);
                INSTRUMENT_SLOT_COUNT],
            slot_volume: [1.0; INSTRUMENT_SLOT_COUNT],
            bus_mix: BusMixState::default(),
            active_bus_activity_count: 0,
            routed_bus_slot_count: 0,
            master_slot_params: Vec::new(),
            master_param_glides: FxSlotGlides::SETTLED,
            master_slot_state: Vec::new(),
            master_active_slot_indices: Vec::new(),
            master_activity_frames: 0,
            pan_positions: DEFAULT_PAN_POSITIONS,
            master_volume: 1.0,
            mixer_gain_ramps: MixerGainRamps::new(sample_rate),
            instrument_param_glides: super::instrument_param_glide::InstrumentParamGlides::new(
                sample_rate,
            ),
            voice_stealing_mode: VoiceStealingMode::AutoBalanced,
            auto_start_loads,
            auto_voice_budget: super::auto_voice_budget::AutoVoiceBudget::new(
                super::voice_budget::VOICE_POOL,
            ),
            audio_misses: 0,
            audio_miss_epoch: 0,
            device_budget_overrun: false,
            smoothed_load_ratio: 0.0,
            previous_block_load: 0.0,
            #[cfg(any(test, feature = "profiling"))]
            cumulative_voice_steals: 0,
            cumulative_voice_admission_drops: 0,
            momentary_fx: Vec::with_capacity(MOMENTARY_FX_CAPACITY),
            tempo_clock: TempoClock::new(sample_rate),
            fx_activity_hold_frames: (sample_rate.saturating_mul(150) / 1000).max(1),
            block_slot_scratch: BlockSlotScratch::new(),
            #[cfg(test)]
            routing_tree_scratch: RoutingTreeBlockScratch::new(),
            #[cfg(feature = "routing-tree-executor")]
            routing_tree_assignment: None,
            #[cfg(feature = "routing-tree-executor")]
            routing_tree_notes_started: false,
            #[cfg(feature = "routing-tree-executor")]
            routing_tree_profile: SynthProfileSnapshot::default(),
            #[cfg(feature = "routing-tree-executor")]
            routing_tree_sounding_voices: 0,
            #[cfg(feature = "routing-tree-executor")]
            routing_tree_source_event_sample_clock: None,
            #[cfg(feature = "routing-tree-executor")]
            routing_tree_rejection: false,
            event_frame_offset: 0,
            dsp_config: DspRuntimeConfig::default(),
            worker_utilization_ppm: None,
            signal_tap: master_signal_tap(),
            output_clipped: false,
            master_nonfinite: false,
            master_cut: super::master_cut::MasterCut::Idle,
            last_block_frames: 0,
            #[cfg(feature = "routing-tree-executor")]
            fx_silence_generation: 0,
            #[cfg(feature = "routing-tree-executor")]
            fx_cut_generation: 0,
        }
    }

    /// Writes instrument and bus signals into `tap` instead of the process's tap.
    pub fn set_signal_tap(&mut self, tap: &'static SignalTap) {
        self.signal_tap = tap;
    }
}
