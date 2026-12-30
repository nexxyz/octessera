use super::super::momentary_fx_state::MomentaryFxState;
use super::super::render_samples::render_preview_sample_voices_block_into;
use super::super::render_voice::synth_voice_render::SynthSourceContext;
use super::super::retired_state::PREVIEW_AUDITION_SLOTS;
use super::super::sample_voice::PreviewSampleVoice;
use super::super::source_worker::lifecycle::OwnerEnvelope;
use super::super::source_worker_protocol::WorkStamp;
use super::super::SynthEngine;
use super::executor::RoutingTreeAssignment;
use super::plan::RoutingTreePlan;
use super::source_bank::RoutingTreeSourceBank;
use super::source_renderer::{render_routing_tree_sources, RoutingTreeSourceBlockScratch};
use crate::synth::dsp_config::BusIdleThreshold;
use crate::synth::signal_tap::{SignalSet, SignalTap};
use crate::synth::types::{
    BUS_COUNT, BUS_SLOTS_PER_BUS, INSTRUMENT_SLOT_COUNT, SAMPLE_VOICE_LANE_CAPACITY,
    SYNTH_VOICE_LANE_CAPACITY,
};

pub(super) const ROUTING_TREE_WORKER_COUNT: usize = 2;
pub(in crate::synth::engine) const ROUTING_TREE_MAX_COST_UNITS: u16 = (SYNTH_VOICE_LANE_CAPACITY
    * super::super::source_worker_load::SOURCE_WORKER_SYNTH_COST_UNITS as usize
    + (SAMPLE_VOICE_LANE_CAPACITY + PREVIEW_AUDITION_SLOTS)
        * super::super::source_worker_load::SOURCE_WORKER_SAMPLE_COST_UNITS as usize
    + BUS_COUNT
        * BUS_SLOTS_PER_BUS
        * super::super::bus_chain_owner::BUS_CHAIN_SLOT_COST_UNITS as usize)
    as u16;

pub(super) struct RoutingTreeWorkerScratch {
    pub(super) slot_out: [Vec<f32>; INSTRUMENT_SLOT_COUNT],
    pub(super) bus_input: [Vec<f32>; BUS_COUNT],
    pub(super) source: RoutingTreeSourceBlockScratch,
    pub(super) preview_active: Vec<bool>,
    pub(super) preview_out: Vec<f32>,
}

impl RoutingTreeWorkerScratch {
    pub(super) fn new() -> Self {
        Self {
            slot_out: std::array::from_fn(|_| vec![0.0; super::super::BLOCK_SLOT_SCRATCH_FRAMES]),
            bus_input: std::array::from_fn(|_| vec![0.0; super::super::BLOCK_SLOT_SCRATCH_FRAMES]),
            source: RoutingTreeSourceBlockScratch::new(),
            preview_active: vec![false; super::super::BLOCK_SLOT_SCRATCH_FRAMES],
            preview_out: vec![0.0; super::super::BLOCK_SLOT_SCRATCH_FRAMES],
        }
    }

    fn prepare(&mut self, frames: usize) -> bool {
        if frames > super::super::BLOCK_SLOT_SCRATCH_FRAMES {
            return false;
        }
        for output in &mut self.slot_out {
            output[..frames].fill(0.0);
        }
        for input in &mut self.bus_input {
            input[..frames].fill(0.0);
        }
        self.preview_active[..frames].fill(false);
        self.preview_out[..frames].fill(0.0);
        self.source.prepare(frames)
    }
}

pub(in crate::synth::engine) struct RoutingTreeOutputBlock {
    pub(in crate::synth::engine) left: Vec<f32>,
    pub(in crate::synth::engine) right: Vec<f32>,
    pub(in crate::synth::engine) source_active: Vec<bool>,
    pub(in crate::synth::engine) bus_active: Vec<bool>,
    pub(super) active_synth_voices: usize,
    pub(super) active_sample_voices: usize,
    /// The voices CPU Guard counts: those not already fading out after a steal.
    pub(super) sounding_voices: usize,
    pub(super) active_preview_sample_voices: usize,
    pub(super) active_momentary_fx: usize,
    pub(super) active_bus_fx_slots: usize,
}

impl RoutingTreeOutputBlock {
    pub(in crate::synth::engine) fn new() -> Self {
        Self {
            left: vec![0.0; super::super::BLOCK_SLOT_SCRATCH_FRAMES],
            right: vec![0.0; super::super::BLOCK_SLOT_SCRATCH_FRAMES],
            source_active: vec![false; super::super::BLOCK_SLOT_SCRATCH_FRAMES],
            bus_active: vec![false; super::super::BLOCK_SLOT_SCRATCH_FRAMES],
            active_synth_voices: 0,
            active_sample_voices: 0,
            sounding_voices: 0,
            active_preview_sample_voices: 0,
            active_momentary_fx: 0,
            active_bus_fx_slots: 0,
        }
    }

    pub(super) fn prepare(&mut self, frames: usize) -> bool {
        if frames > super::super::BLOCK_SLOT_SCRATCH_FRAMES {
            return false;
        }
        self.left[..frames].fill(0.0);
        self.right[..frames].fill(0.0);
        self.source_active[..frames].fill(false);
        self.bus_active[..frames].fill(false);
        self.active_synth_voices = 0;
        self.active_sample_voices = 0;
        self.sounding_voices = 0;
        self.active_preview_sample_voices = 0;
        self.active_momentary_fx = 0;
        self.active_bus_fx_slots = 0;
        true
    }
}

pub(in crate::synth::engine) struct RoutingTreeOwnerData {
    pub(super) scratch: RoutingTreeWorkerScratch,
    pub(in crate::synth::engine) output: RoutingTreeOutputBlock,
    pub(in crate::synth::engine) source_bank: Option<Box<RoutingTreeSourceBank>>,
    pub(in crate::synth::engine) preview_sample_voices:
        [Option<PreviewSampleVoice>; PREVIEW_AUDITION_SLOTS],
    pub(super) preview_sample_orders: [u64; PREVIEW_AUDITION_SLOTS],
    pub(in crate::synth::engine) momentary_fx: Vec<MomentaryFxState>,
    pub(super) retired_preview_samples: [Option<PreviewSampleVoice>; PREVIEW_AUDITION_SLOTS],
    pub(in crate::synth::engine) retired_momentary_fx:
        [Option<MomentaryFxState>; super::super::control::MOMENTARY_FX_CAPACITY],
    pub(super) fx_silence_generation: u32,
    pub(super) fx_cut_generation: u32,
}

impl RoutingTreeOwnerData {
    pub(super) fn new(source_bank: Box<RoutingTreeSourceBank>, engine: &SynthEngine) -> Self {
        Self {
            scratch: RoutingTreeWorkerScratch::new(),
            output: RoutingTreeOutputBlock::new(),
            source_bank: Some(source_bank),
            preview_sample_voices: std::array::from_fn(|_| None),
            preview_sample_orders: [0; PREVIEW_AUDITION_SLOTS],
            momentary_fx: Vec::with_capacity(super::super::control::MOMENTARY_FX_CAPACITY),
            retired_preview_samples: std::array::from_fn(|_| None),
            retired_momentary_fx: std::array::from_fn(|_| None),
            fx_silence_generation: engine.fx_silence_generation,
            fx_cut_generation: engine.fx_cut_generation,
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::synth::engine) struct RoutingTreeWorkerContext {
    pub(super) slot_worker: [u8; INSTRUMENT_SLOT_COUNT],
    pub(in crate::synth::engine) bus_worker: [u8; BUS_COUNT],
    pub(super) slot_route: [super::super::render_plan::RenderPlanRoute; INSTRUMENT_SLOT_COUNT],
    pub(super) slot_volume: [f32; INSTRUMENT_SLOT_COUNT],
    pub(super) slot_pan_gains: [(f32, f32); INSTRUMENT_SLOT_COUNT],
    pub(super) bus_pan_gains: [(f32, f32); BUS_COUNT],
    pub(super) bus_volume: [f32; BUS_COUNT],
    pub(super) mixer_gain_ramps: super::super::mixer_gain_ramp::MixerGainRamps,
    pub(in crate::synth::engine) bus_count: usize,
    pub(super) sample_rate: u32,
    pub(super) synth_context: SynthSourceContext,
    pub(super) bus_idle_threshold: BusIdleThreshold,
    pub(super) fx_activity_hold_frames: u32,
    pub(super) signals: SignalSet,
    pub(super) measures_peaks: bool,
    pub(super) signal_tap: &'static SignalTap,
    pub(super) fx_silence_generation: u32,
    pub(super) fx_cut_generation: u32,
    pub(super) tempo_clock: crate::synth::tempo_clock::TempoClock,
}

impl RoutingTreeWorkerContext {
    pub(in crate::synth::engine) fn from_engine(
        engine: &SynthEngine,
        assignment: &RoutingTreeAssignment,
        base_sample_clock: u64,
    ) -> Option<Self> {
        let bus_count = engine.bus_mix.pan_pos.len();
        if bus_count > BUS_COUNT
            || assignment.plan != RoutingTreePlan::from_render_plan(&engine.render_plan)
        {
            return None;
        }
        Some(Self {
            slot_worker: std::array::from_fn(|slot| {
                assignment
                    .worker_for_slot(slot)
                    .map_or(u8::MAX, |worker| worker as u8)
            }),
            bus_worker: std::array::from_fn(|bus| {
                assignment
                    .worker_for_bus(bus)
                    .map_or(u8::MAX, |worker| worker as u8)
            }),
            slot_route: std::array::from_fn(|slot| engine.render_plan.instrument_slots[slot].route),
            slot_volume: engine.slot_volume,
            slot_pan_gains: engine.slot_pan_gains,
            bus_pan_gains: std::array::from_fn(|bus| {
                engine
                    .bus_mix
                    .pan_gains
                    .get(bus)
                    .copied()
                    .unwrap_or((1.0, 1.0))
            }),
            bus_volume: std::array::from_fn(|bus| {
                engine.bus_mix.volume.get(bus).copied().unwrap_or(1.0)
            }),
            mixer_gain_ramps: engine.mixer_gain_ramps,
            bus_count,
            sample_rate: engine.sample_rate,
            synth_context: engine.synth_source_context(base_sample_clock),
            bus_idle_threshold: engine.dsp_config.bus_idle_threshold,
            fx_activity_hold_frames: engine.fx_activity_hold_frames,
            signals: engine.signal_tap.selected(),
            measures_peaks: engine.signal_tap.measures_peaks(),
            signal_tap: engine.signal_tap,
            fx_silence_generation: engine.fx_silence_generation,
            fx_cut_generation: engine.fx_cut_generation,
            tempo_clock: engine.tempo_clock,
        })
    }
}

pub(in crate::synth::engine) fn render_owner(
    owner: &mut OwnerEnvelope,
    context: RoutingTreeWorkerContext,
    stamp: WorkStamp,
) -> Result<u16, ()> {
    if owner.parity >= ROUTING_TREE_WORKER_COUNT
        || owner.runtime_generation != stamp.runtime_generation
        || context.bus_count > BUS_COUNT
    {
        return Err(());
    }
    for carrier in owner.bus_carriers.iter_mut().flatten() {
        if carrier.owner.is_some() && !carrier.scratch.prepare(stamp.frames) {
            return Err(());
        }
    }
    let Some(mut routing) = owner.routing_tree.take() else {
        return Err(());
    };
    if routing.fx_silence_generation != context.fx_silence_generation {
        routing.fx_silence_generation = context.fx_silence_generation;
        for carrier in owner.bus_carriers.iter_mut().flatten() {
            carrier.silence();
        }
        if let Some(bank) = routing.source_bank.as_mut() {
            bank.end_poisoned_voices();
        }
        super::super::retired_state::retire_momentary_states(
            &mut routing.momentary_fx,
            &mut routing.retired_momentary_fx,
        );
    }
    if routing.fx_cut_generation != context.fx_cut_generation {
        routing.fx_cut_generation = context.fx_cut_generation;
        for carrier in owner.bus_carriers.iter_mut().flatten() {
            carrier.silence();
        }
        super::super::retired_state::cut_momentary_states(
            &mut routing.momentary_fx,
            &mut routing.retired_momentary_fx,
        );
    }
    let result = if !routing.scratch.prepare(stamp.frames) || !routing.output.prepare(stamp.frames)
    {
        Err(())
    } else {
        let Some(source_bank) = routing.source_bank.as_mut() else {
            return Err(());
        };
        render_routing_tree_sources(
            source_bank,
            stamp.frames,
            stamp.base_sample_clock,
            &context.synth_context,
            context.sample_rate,
            &mut routing.scratch.source,
            &mut routing.scratch.slot_out,
        );
        if !valid_source_residency(owner, &routing, &context) {
            Err(())
        } else {
            render_preview_sample_voices_block_into(
                &mut routing.preview_sample_voices,
                stamp.frames,
                &mut routing.scratch.preview_out,
                &mut routing.scratch.preview_active,
                &mut routing.retired_preview_samples,
            );
            super::component_renderer::stage_components(
                owner,
                &mut routing,
                &context,
                stamp.frames,
                context.tempo_clock.beat_at(stamp.base_sample_clock),
            )
        }
    };
    owner.routing_tree = Some(routing);
    result
}

fn valid_source_residency(
    owner: &OwnerEnvelope,
    routing: &RoutingTreeOwnerData,
    context: &RoutingTreeWorkerContext,
) -> bool {
    let Some(source) = routing.source_bank.as_ref() else {
        return false;
    };
    source
        .synth
        .iter()
        .filter(|voice| voice.active)
        .all(|voice| {
            let slot = voice.instrument_slot as usize;
            slot < INSTRUMENT_SLOT_COUNT && context.slot_worker[slot] == owner.parity as u8
        })
        && source
            .sample
            .iter()
            .filter(|voice| voice.active)
            .all(|voice| {
                let slot = voice.instrument_slot as usize;
                slot < INSTRUMENT_SLOT_COUNT && context.slot_worker[slot] == owner.parity as u8
            })
}
