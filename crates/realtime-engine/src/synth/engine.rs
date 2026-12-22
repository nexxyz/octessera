use super::dsp_config::DspRuntimeConfig;
use super::fx::{
    master_fx_state_matches_params, process_master_fx_slot, FxBusState, MasterFxState,
};
use super::fx_param_glide::FxSlotGlides;
use super::fx_params::FxBusParams;
use super::pluck_string::PluckRings;
use super::runtime_state::*;
use super::signal_tap::{master_signal_tap, SignalSource, SignalTap};
use super::synth_voice_pool::SynthVoicePool;
use super::tempo_clock::TempoClock;
use super::types::*;
use render_voice::{refresh_synth_voice_render_cache, SynthVoiceRenderConfig};
use serde_json::Value;
use std::collections::BTreeMap;

#[cfg(test)]
mod admission_tests;
#[cfg(test)]
mod auto_miss_tests;
#[cfg(test)]
mod auto_pan_output_tests;
mod auto_voice_budget;
#[cfg(test)]
mod auto_voice_budget_miss_tests;
#[cfg(test)]
mod auto_voice_budget_tests;
mod block_slot_scratch;
mod bus_chain_owner;
#[cfg(test)]
mod bus_chain_owner_tests;
mod bus_mix_state;
#[cfg(test)]
mod bus_momentary_tail_tests;
mod construction;
mod control;
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod delay_clock_tests;
#[cfg(test)]
mod delay_glide_apply_tests;
mod duck_source;
mod dynamic_control;
#[cfg(test)]
mod dynamic_control_tests;
#[cfg(test)]
mod event_offset_tests;
mod fm_render;
#[cfg(test)]
mod fx_blend_bits_tests;
#[cfg(test)]
mod fx_param_glide_tests;
#[cfg(test)]
mod glide_unison_tests;
#[cfg(test)]
mod idle_chain_tests;
mod inline_source_executor;
mod instrument_param_glide;
#[cfg(test)]
mod lfo_clock_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod live_param_glide_cost_tests;
mod live_pitch_shift;
#[cfg(test)]
mod master_chain_tests;
mod master_cut;
mod mix_stage;
mod mixer_gain_ramp;
mod momentary_fx_state;
mod momentary_fx_voice;
#[cfg(test)]
mod nonfinite_output_tests;
#[cfg(test)]
mod nonfinite_voice_tests;
mod note_control;
mod note_on_lane;
#[cfg(test)]
mod output_stereo_bus_tests;
mod pan_law;
#[cfg(all(test, feature = "routing-tree-executor"))]
mod pitch_shift_routing_tree_tests;
mod prepared_control_apply;
mod prepared_control_prepare;
mod prepared_momentary_fx;
mod render;
#[cfg(test)]
mod render_block_tests;
mod render_momentary_fx;
mod render_plan;
#[cfg(test)]
mod render_robustness_tests;
mod render_routing;
mod render_samples;
#[cfg(test)]
mod render_synth;
#[cfg(test)]
mod render_synth_block_tests;
#[cfg(test)]
mod render_tests;
mod render_voice;
mod retired_state;
#[cfg(any(test, feature = "routing-tree-executor"))]
mod routing_tree;
#[cfg(test)]
mod sample_buffer_view_tests;
#[cfg(test)]
mod sample_filter_block_tests;
#[cfg(test)]
mod sample_loop_identity_tests;
#[cfg(test)]
mod sample_loop_tests;
#[cfg(test)]
mod sample_playhead_precision_tests;
#[cfg(test)]
mod sample_shape_tests;
mod sample_voice;
mod sample_voice_loop;
mod sample_voice_pool;
mod sample_voice_renderer;
mod sample_voice_shape;
#[cfg(test)]
mod slot_bend_tests;
mod slot_voicing;
#[cfg(test)]
mod source_lane_prefix_tests;
#[cfg(feature = "routing-tree-executor")]
mod source_worker;
mod source_worker_health;
mod source_worker_load;
mod source_worker_protocol;
mod source_worker_retirement;
#[cfg(test)]
mod steal_fade_tests;
#[cfg(test)]
mod stop_cut_tests;
mod synth_note_on;
#[cfg(test)]
mod tempo_clock_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod unison_max_voices_tests;
#[cfg(test)]
mod unison_voice_tests;
#[cfg(test)]
mod vibrato_tests;
mod voice_block_sum;
mod voice_budget;
#[cfg(test)]
mod voice_lane_allocation_tests;
#[cfg(test)]
mod voice_limit_tests;

pub use momentary_fx_voice::{
    CrushParams, DubThrowParams, FreezeParams, OctaveSweepParams, PitchShiftParams, ReverseParams,
    StutterParams, SyncedLen, TapeStopParams, TranceGateParams, WashParams,
};
pub use prepared_control_prepare::{
    prepare_audio_config, prepare_fx_bus_slot, prepare_global_fx_slot,
    prepare_instrument_slot_config, prepare_instruments_config, PreparedAudioConfig,
    PreparedFxBusSlot, PreparedGlobalFxSlot, PreparedInstrumentSlot, PreparedInstrumentsConfig,
};
pub use prepared_momentary_fx::{
    prepare_momentary_fx_start_with_epoch, prepare_momentary_fx_update, MomentaryFxParams,
    PreparedMomentaryFxStart, PreparedMomentaryFxUpdate,
};
pub use retired_state::RetiredAudioState;
use retired_state::PREVIEW_AUDITION_SLOTS;
#[cfg(feature = "routing-tree-executor")]
pub use source_worker::lifecycle::SourceWorkerLifecycle;
#[cfg(all(any(test, feature = "test-support"), feature = "routing-tree-executor"))]
pub use source_worker::observer::{
    install_source_worker_shutdown_probe_for_test, SourceWorkerOwnerIdentity,
    SourceWorkerShutdownProbeGuard,
};
#[cfg(all(feature = "routing-tree-executor", any(test, feature = "test-support")))]
pub use source_worker::RoutingTreePipelineProbe;
#[cfg(feature = "routing-tree-executor")]
pub use source_worker::SourceWorkerRuntime;
pub use source_worker_health::{SourceWorkerHealth, SourceWorkerHealthSnapshot};
pub use source_worker_load::{
    SOURCE_WORKER_MAX_COST_UNITS, SOURCE_WORKER_SAMPLE_COST_UNITS, SOURCE_WORKER_SYNTH_COST_UNITS,
};
#[cfg(feature = "routing-tree-executor")]
pub use source_worker_protocol::SourceWorkerSetupError;
pub use source_worker_protocol::ROUTING_TREE_WORKER_THREAD_NAMES;
pub use source_worker_protocol::{
    SourceWorkerMode, SourceWorkerRenderDisposition, SourceWorkerRetirementError,
    SourceWorkerShutdown, SourceWorkerStartHook, WorkStamp,
};
#[cfg(all(any(test, feature = "test-support"), feature = "routing-tree-executor"))]
pub use source_worker_retirement::SourceWorkerHoldControl;
pub use source_worker_retirement::SourceWorkerRetirement;

use block_slot_scratch::BlockSlotScratch;
use bus_chain_owner::BusChainFrameOutput;
#[cfg(test)]
use bus_chain_owner::BusChainOwner;
pub use bus_chain_owner::BUS_CHAIN_SLOT_COST_UNITS;
use bus_mix_state::BusMixState;
use control::MOMENTARY_FX_CAPACITY;
#[cfg(test)]
use live_pitch_shift::PITCH_FILL_FRAMES;
use mixer_gain_ramp::MixerGainRamps;
pub(super) use momentary_fx_state::is_momentary_fx_type;
#[cfg(test)]
use momentary_fx_state::parse_momentary_fx_kind;
use momentary_fx_state::{MomentaryFxKind, MomentaryFxState};
use pan_law::{pan_gains, pan_gains_float};
use render_plan::RenderPlan;
use render_plan::{slot_route, InstrumentKind};
#[cfg(feature = "routing-tree-executor")]
use routing_tree::executor::RoutingTreeAssignment;
#[cfg(test)]
use routing_tree::executor::RoutingTreeBlockScratch;
use sample_voice::{sample_slot_for_note, PreviewSampleVoice, SampleBufferView, SampleVoice};
use sample_voice_pool::SampleVoicePool;

#[cfg(test)]
pub(in crate::synth) const FREEZE_INJECT_MS: u32 = momentary_fx_voice::FREEZE_INJECT_MS;

pub struct SynthEngine {
    sample_rate: u32,
    sample_clock: u64,
    /// The frames the inline output skipped while the engine was idle: CPU Guard Auto's holds
    /// count them with the sample clock, so the budget recovers through silence.
    idle_frames: u64,
    slot_kind: [InstrumentKind; INSTRUMENT_SLOT_COUNT],
    instruments: [SynthConfig; INSTRUMENT_SLOT_COUNT],
    drum_voices: [[DrumVoiceConfig; 8]; INSTRUMENT_SLOT_COUNT],
    synth_render_configs: [SynthVoiceRenderConfig; INSTRUMENT_SLOT_COUNT],
    synth_render_revisions: [u32; INSTRUMENT_SLOT_COUNT],
    sample_banks: Vec<SampleBankConfig>,
    mods: [InstrumentMod; INSTRUMENT_SLOT_COUNT],
    voicing: [slot_voicing::SlotVoicing; INSTRUMENT_SLOT_COUNT],
    next_unison_group: u32,
    synth_voice_pool: SynthVoicePool,
    synth_voice_rings: PluckRings,
    sample_voice_pool: SampleVoicePool,
    active_synth_slots: [bool; INSTRUMENT_SLOT_COUNT],
    active_sample_slots: [bool; INSTRUMENT_SLOT_COUNT],
    preview_sample_voices: [Option<PreviewSampleVoice>; PREVIEW_AUDITION_SLOTS],
    preview_sample_orders: [u64; PREVIEW_AUDITION_SLOTS],
    preview_sample_next_order: u64,
    pending_render_retired: RetiredAudioState,
    render_plan: RenderPlan,
    slot_route: [usize; INSTRUMENT_SLOT_COUNT],
    slot_pan_pos: [usize; INSTRUMENT_SLOT_COUNT],
    slot_pan_gains: [(f32, f32); INSTRUMENT_SLOT_COUNT],
    slot_volume: [f32; INSTRUMENT_SLOT_COUNT],
    bus_mix: BusMixState,
    active_bus_activity_count: usize,
    routed_bus_slot_count: usize,
    master_slot_params: Vec<FxBusParams>,
    master_param_glides: FxSlotGlides<GLOBAL_FX_SLOT_COUNT>,
    master_slot_state: Vec<MasterFxState>,
    master_active_slot_indices: Vec<usize>,
    master_activity_frames: u32,
    pan_positions: usize,
    master_volume: f32,
    mixer_gain_ramps: MixerGainRamps,
    instrument_param_glides: instrument_param_glide::InstrumentParamGlides,
    voice_stealing_mode: VoiceStealingMode,
    auto_start_loads: AutoStartLoads,
    auto_voice_budget: auto_voice_budget::AutoVoiceBudget,
    /// The underruns and missed quanta since the patch load or CPU Guard mode the engine plays
    /// began, in every CPU Guard mode, and which of those this is.
    audio_misses: u32,
    audio_miss_epoch: u32,
    /// More voices sound than the device budget allows while the routing tree holds them; its
    /// next controls window fades the excess.
    device_budget_overrun: bool,
    smoothed_load_ratio: f32,
    /// The previous block's own load: an overload has to hold for two blocks in a row, so a
    /// burst is cut at once but a single slow block is not.
    previous_block_load: f32,
    #[cfg(any(test, feature = "profiling"))]
    cumulative_voice_steals: u64,
    cumulative_voice_admission_drops: u64,
    momentary_fx: Vec<MomentaryFxState>,
    tempo_clock: TempoClock,
    fx_activity_hold_frames: u32,
    block_slot_scratch: BlockSlotScratch,
    #[cfg(test)]
    routing_tree_scratch: RoutingTreeBlockScratch,
    #[cfg(feature = "routing-tree-executor")]
    routing_tree_assignment: Option<RoutingTreeAssignment>,
    #[cfg(feature = "routing-tree-executor")]
    routing_tree_notes_started: bool,
    #[cfg(feature = "routing-tree-executor")]
    routing_tree_profile: SynthProfileSnapshot,
    /// The voices the routing tree last rendered that are not fading out after a steal.
    #[cfg(feature = "routing-tree-executor")]
    routing_tree_sounding_voices: usize,
    #[cfg(feature = "routing-tree-executor")]
    routing_tree_source_event_sample_clock: Option<u64>,
    #[cfg(feature = "routing-tree-executor")]
    routing_tree_rejection: bool,
    event_frame_offset: u32,
    dsp_config: DspRuntimeConfig,
    worker_utilization_ppm: Option<u32>,
    signal_tap: &'static SignalTap,
    output_clipped: bool,
    master_nonfinite: bool,
    master_cut: master_cut::MasterCut,
    last_block_frames: usize,
    #[cfg(feature = "routing-tree-executor")]
    fx_silence_generation: u32,
    #[cfg(feature = "routing-tree-executor")]
    fx_cut_generation: u32,
}

#[derive(Clone, Copy, Debug, Default)]
#[cfg(test)]
pub(super) struct SlotFrameOutput {
    pub sample: f32,
    pub active: bool,
}

pub const BLOCK_SLOT_SCRATCH_FRAMES: usize = 2048;

impl SynthEngine {
    fn voice_pools_home(&self) -> bool {
        if !self.synth_voice_pool.has_home() || !self.sample_voice_pool.has_home() {
            return false;
        }
        #[cfg(feature = "routing-tree-executor")]
        if self.routing_tree_assignment.is_some()
            && self.routing_tree_source_event_sample_clock.is_none()
        {
            return false;
        }
        true
    }

    #[inline]
    fn routing_tree_rejects_control_mutation(&mut self) -> bool {
        #[cfg(feature = "routing-tree-executor")]
        if self.routing_tree_assignment.is_some()
            && self.routing_tree_source_event_sample_clock.is_none()
        {
            self.reject_routing_tree_mutation_for_control();
            return true;
        }
        false
    }

    pub(in crate::synth::engine) fn record_voice_steal(&mut self) {
        #[cfg(any(test, feature = "profiling"))]
        {
            self.cumulative_voice_steals = self.cumulative_voice_steals.saturating_add(1);
        }
    }

    pub(in crate::synth::engine) fn record_voice_admission_drop(&mut self) {
        self.cumulative_voice_admission_drops =
            self.cumulative_voice_admission_drops.saturating_add(1);
    }

    pub fn profile_snapshot(&self) -> SynthProfileSnapshot {
        if !self.voice_pools_home() {
            #[cfg(feature = "routing-tree-executor")]
            if self.routing_tree_assignment.is_some() {
                return self.routing_tree_profile;
            }
            return SynthProfileSnapshot::default();
        }
        let active_synth_voices = self.synth_voice_pool.active_total().unwrap_or(0);
        let active_sample_voices = self.sample_voice_pool.active_total().unwrap_or(0);
        SynthProfileSnapshot {
            active_synth_voices,
            active_sample_voices,
            active_preview_sample_voices: self
                .preview_sample_voices
                .iter()
                .filter(|voice| voice.is_some())
                .count(),
            active_momentary_fx: self.momentary_fx.len(),
            active_bus_fx_slots: self
                .bus_mix
                .chains
                .iter()
                .map(|chain| chain.active_slot_count)
                .sum(),
            active_global_fx_slots: self.master_active_slot_indices.len(),
            #[cfg(any(test, feature = "profiling"))]
            cumulative_voice_steals: self.cumulative_voice_steals,
            cumulative_voice_admission_drops: self.cumulative_voice_admission_drops,
        }
    }

    pub fn is_idle(&self) -> bool {
        !self.has_active_synth_voices()
            && !self.has_active_sample_voices()
            && self.preview_sample_voices.iter().all(Option::is_none)
            && self.momentary_fx.is_empty()
            && self.active_bus_activity_count == 0
            && self
                .bus_mix
                .chains
                .iter()
                .all(|chain| chain.assigned_worker.is_none())
            && self.master_activity_frames == 0
            && self.master_cut == master_cut::MasterCut::Idle
    }

    fn has_active_synth_voices(&self) -> bool {
        self.synth_voice_pool
            .active_total()
            .is_some_and(|count| count > 0)
    }

    fn has_active_sample_voices(&self) -> bool {
        self.sample_voice_pool
            .active_total()
            .is_some_and(|count| count > 0)
    }

    pub fn take_pending_render_retired(&mut self) -> RetiredAudioState {
        std::mem::take(&mut self.pending_render_retired)
    }

    pub fn pending_render_retired_is_empty(&self) -> bool {
        self.pending_render_retired
            .preview_sample_voices
            .iter()
            .all(Option::is_none)
            && self.pending_render_retired.bus_mix.chains.is_empty()
            && self
                .pending_render_retired
                .displaced_momentary_fx
                .iter()
                .all(Option::is_none)
            && self.pending_render_retired.sample_voices.is_empty()
    }

    pub fn dsp_config(&self) -> DspRuntimeConfig {
        self.dsp_config
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn observe_worker_utilization(&mut self, utilization_ppm: u32) {
        self.worker_utilization_ppm = Some(utilization_ppm);
    }
}
