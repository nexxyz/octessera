use super::super::dsp_config::BusIdleThreshold;
use super::super::fx::{
    advance_idle_duck, fx_bus_state_can_preserve, land_loaded_delay_time, process_fx_bus_slot,
    FxBusState,
};
use super::super::fx_param::{FxParamId, FxParamMutation};
use super::super::fx_param_glide::FxSlotGlides;
use super::super::fx_params::{FxBusParams, FxKind};
use super::super::types::BUS_SLOTS_PER_BUS;
#[cfg(feature = "routing-tree-executor")]
use super::source_worker_load::SOURCE_WORKER_MAX_COST_UNITS;

pub const BUS_CHAIN_SLOT_COST_UNITS: u16 = 4;

pub(super) const fn fx_kind_cost(kind: FxKind) -> u16 {
    match kind {
        FxKind::None => 0,
        FxKind::Duck | FxKind::Distortion | FxKind::Bitcrusher => 1,
        FxKind::Tremolo | FxKind::Delay | FxKind::Glitch | FxKind::AutoPan | FxKind::Saturator => 2,
        FxKind::Vibrato | FxKind::Chorus | FxKind::Flanger | FxKind::Reverb | FxKind::Eq => 3,
        FxKind::FilterLfo | FxKind::Wah | FxKind::Compressor | FxKind::Vinyl => {
            BUS_CHAIN_SLOT_COST_UNITS
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BusChainFrameOutput {
    pub(super) mono: f32,
    pub(super) auto_pan_pos: Option<f32>,
    pub(super) spread: f32,
}

pub(super) struct BusChainBlockScratch {
    pub(super) resolved_duck: [Vec<f32>; BUS_SLOTS_PER_BUS],
    pub(super) mono_output: Vec<f32>,
    pub(super) auto_pan_pos: Vec<f32>,
    pub(super) active: Vec<bool>,
    /// Frames the chain ran; an idle bus skips its slots.
    pub(super) chain_ran: Vec<bool>,
    pub(super) processed_prefix: usize,
    pub(super) spread: f32,
    pub(super) executed: bool,
}

impl BusChainBlockScratch {
    pub(super) fn new() -> Self {
        Self {
            resolved_duck: std::array::from_fn(|_| vec![0.0; super::BLOCK_SLOT_SCRATCH_FRAMES]),
            mono_output: vec![0.0; super::BLOCK_SLOT_SCRATCH_FRAMES],
            auto_pan_pos: vec![f32::NAN; super::BLOCK_SLOT_SCRATCH_FRAMES],
            active: vec![false; super::BLOCK_SLOT_SCRATCH_FRAMES],
            chain_ran: vec![false; super::BLOCK_SLOT_SCRATCH_FRAMES],
            processed_prefix: 0,
            spread: 0.0,
            executed: false,
        }
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn prepare(&mut self, frames: usize) -> bool {
        if frames > super::BLOCK_SLOT_SCRATCH_FRAMES {
            return false;
        }
        for buffer in &mut self.resolved_duck {
            buffer[..frames].fill(0.0);
        }
        self.mono_output[..frames].fill(0.0);
        self.auto_pan_pos[..frames].fill(f32::NAN);
        self.active[..frames].fill(false);
        self.chain_ran[..frames].fill(false);
        self.processed_prefix = 0;
        self.spread = 0.0;
        self.executed = false;
        true
    }

    pub(super) fn prepare_for_render(&mut self, frames: usize) -> bool {
        if frames > super::BLOCK_SLOT_SCRATCH_FRAMES {
            return false;
        }
        self.mono_output[..frames].fill(0.0);
        self.auto_pan_pos[..frames].fill(f32::NAN);
        self.active[..frames].fill(false);
        self.chain_ran[..frames].fill(false);
        self.processed_prefix = 0;
        self.spread = 0.0;
        self.executed = false;
        true
    }
}

#[cfg(feature = "routing-tree-executor")]
pub(super) struct BusChainCarrier {
    pub(super) logical_bus_id: usize,
    pub(super) owner: Option<BusChainOwner>,
    pub(super) scratch: BusChainBlockScratch,
    #[cfg(feature = "routing-tree-executor")]
    pub(super) routing_tree_spread_state: Option<super::render_routing::FxBusOutputSpreadState>,
}

#[cfg(feature = "routing-tree-executor")]
impl BusChainCarrier {
    pub(super) fn new(logical_bus_id: usize, owner: Option<BusChainOwner>) -> Self {
        Self {
            logical_bus_id,
            owner,
            scratch: BusChainBlockScratch::new(),
            #[cfg(feature = "routing-tree-executor")]
            routing_tree_spread_state: None,
        }
    }

    pub(super) fn cost_units(&self) -> u16 {
        self.owner.as_ref().map_or(0, BusChainOwner::cost_units)
    }

    pub(super) fn silence(&mut self) {
        if let Some(owner) = self.owner.as_mut() {
            owner.silence();
        }
        if let Some(spread) = self.routing_tree_spread_state.as_mut() {
            spread.silence();
        }
    }

    pub(super) fn within_worker_capacity(&self) -> bool {
        self.cost_units() <= SOURCE_WORKER_MAX_COST_UNITS
    }
}

#[derive(Clone, Debug)]
pub(super) struct BusChainSlot {
    pub(super) params: FxBusParams,
    pub(super) state: FxBusState,
    pub(super) cost: u16,
}

#[derive(Clone, Debug)]
pub(super) struct BusChainOwner {
    pub(super) logical_bus_id: usize,
    pub(super) slot_params: [FxBusParams; BUS_SLOTS_PER_BUS],
    pub(super) slot_state: [FxBusState; BUS_SLOTS_PER_BUS],
    pub(super) slot_costs: [u16; BUS_SLOTS_PER_BUS],
    param_glides: FxSlotGlides<BUS_SLOTS_PER_BUS>,
    pub(super) active_slot_indices: [usize; BUS_SLOTS_PER_BUS],
    pub(super) active_slot_count: usize,
    pub(super) render_hold_frames: u32,
    pub(super) quiet_frames: u32,
    pub(super) assigned_worker: Option<usize>,
}

impl BusChainOwner {
    pub(super) fn new(
        logical_bus_id: usize,
        slot_params: [FxBusParams; BUS_SLOTS_PER_BUS],
        slot_state: [FxBusState; BUS_SLOTS_PER_BUS],
        slot_costs: [u16; BUS_SLOTS_PER_BUS],
    ) -> Self {
        let (active_slot_indices, active_slot_count) = active_slots(&slot_params);
        Self {
            logical_bus_id,
            slot_params,
            slot_state,
            slot_costs,
            param_glides: FxSlotGlides::SETTLED,
            active_slot_indices,
            active_slot_count,
            render_hold_frames: 0,
            quiet_frames: 0,
            assigned_worker: None,
        }
    }

    pub(super) fn from_slot(logical_bus_id: usize, slot_index: usize, slot: BusChainSlot) -> Self {
        let mut owner = Self::new(
            logical_bus_id,
            std::array::from_fn(|_| FxBusParams::None),
            std::array::from_fn(|_| FxBusState::None),
            [0; BUS_SLOTS_PER_BUS],
        );
        let slot_index = slot_index.min(BUS_SLOTS_PER_BUS - 1);
        owner.slot_params[slot_index] = slot.params;
        owner.slot_state[slot_index] = slot.state;
        owner.slot_costs[slot_index] = slot.cost;
        owner.refresh_active_slots();
        owner
    }

    /// One frame through the active slots; raises `spread` to the largest Delay spread times mix
    /// and returns the output with the AutoPan position, NaN without AutoPan.
    #[inline(always)]
    fn process_frame(
        &mut self,
        input: f32,
        resolved_duck: impl Fn(usize) -> f32,
        sample_rate: u32,
        spread: &mut f32,
    ) -> (f32, f32) {
        if self.param_glides.is_active() {
            self.param_glides.advance(&mut self.slot_params);
        }
        let mut processed = input;
        let mut auto_pan_pos = f32::NAN;
        for slot_index in self
            .active_slot_indices
            .iter()
            .take(self.active_slot_count)
            .copied()
        {
            processed = process_fx_bus_slot(
                &self.slot_params[slot_index],
                &mut self.slot_state[slot_index],
                processed,
                resolved_duck(slot_index),
                sample_rate,
            );
            match (&self.slot_params[slot_index], &self.slot_state[slot_index]) {
                (
                    FxBusParams::Delay {
                        mix,
                        spread: slot_spread,
                        ..
                    },
                    _,
                ) => {
                    *spread = spread.max(slot_spread * mix);
                }
                (_, FxBusState::AutoPan { pos, .. }) => {
                    auto_pan_pos = pos.clamp(0.0, 1.0);
                }
                _ => {}
            }
        }
        (processed, auto_pan_pos)
    }

    #[cfg(test)]
    pub(super) fn process(
        &mut self,
        input: f32,
        resolved_duck: &[f32; BUS_SLOTS_PER_BUS],
        sample_rate: u32,
    ) -> BusChainFrameOutput {
        let mut spread = 0.0;
        let (mono, auto_pan_pos) =
            self.process_frame(input, |slot| resolved_duck[slot], sample_rate, &mut spread);
        BusChainFrameOutput {
            mono,
            auto_pan_pos: (!auto_pan_pos.is_nan()).then_some(auto_pan_pos),
            spread,
        }
    }

    pub(super) fn process_block(
        &mut self,
        scratch: &mut BusChainBlockScratch,
        input: &[f32],
        frames: usize,
        sample_rate: u32,
        threshold: BusIdleThreshold,
        hold_frames: u32,
    ) -> Result<u16, ()> {
        if input.len() < frames || !scratch.prepare_for_render(frames) || sample_rate == 0 {
            return Err(());
        }
        let cost = self.cost_units();
        let hold_frames = hold_frames.saturating_add(self.longest_repeat_frames(sample_rate));
        let mut idle_from = None;
        for (frame, &input) in input[..frames].iter().enumerate() {
            let active = input.abs() > 1.0e-5 || self.is_active();
            scratch.active[frame] = active;
            if !active {
                idle_from.get_or_insert(frame);
                self.observe(input, 0.0, threshold, sample_rate);
                self.observe_render_hold(false, false, hold_frames);
                continue;
            }
            if let Some(start) = idle_from.take() {
                self.advance_idle_ducks(&scratch.resolved_duck, start..frame, sample_rate);
            }
            scratch.executed = true;
            scratch.chain_ran[frame] = true;
            let (processed, auto_pan_pos) = self.process_frame(
                input,
                |slot| scratch.resolved_duck[slot][frame],
                sample_rate,
                &mut scratch.spread,
            );
            scratch.mono_output[frame] = processed;
            scratch.auto_pan_pos[frame] = auto_pan_pos;
            self.observe(input, processed, threshold, sample_rate);
            let input_present = input.abs() > 1.0e-5;
            let output_present = processed.abs() > 1.0e-5;
            self.observe_render_hold(input_present, output_present, hold_frames);
            scratch.active[frame] = self.is_active();
        }
        if let Some(start) = idle_from {
            self.advance_idle_ducks(&scratch.resolved_duck, start..frames, sample_rate);
        }
        scratch.processed_prefix = frames;
        Ok(if scratch.executed { cost } else { 0 })
    }

    fn advance_idle_ducks(
        &mut self,
        resolved_duck: &[Vec<f32>; BUS_SLOTS_PER_BUS],
        idle: std::ops::Range<usize>,
        sample_rate: u32,
    ) {
        for slot in self
            .active_slot_indices
            .iter()
            .take(self.active_slot_count)
            .copied()
        {
            if let FxBusParams::Duck { .. } = self.slot_params[slot] {
                let peak = resolved_duck[slot][idle.clone()]
                    .iter()
                    .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
                advance_idle_duck(
                    &mut self.slot_state[slot],
                    &self.slot_params[slot],
                    peak,
                    idle.len(),
                    sample_rate,
                );
            }
        }
    }

    pub(super) fn replace_slot(
        &mut self,
        slot_index: usize,
        params: FxBusParams,
        state: FxBusState,
        cost: u16,
    ) -> Option<BusChainSlot> {
        if slot_index >= BUS_SLOTS_PER_BUS {
            return Some(BusChainSlot {
                params,
                state,
                cost,
            });
        }
        let previous_params = self.slot_params[slot_index];
        let previous_cost = self.slot_costs[slot_index];
        let previous_state = std::mem::replace(&mut self.slot_state[slot_index], state);
        let preserved_state =
            fx_bus_state_can_preserve(&previous_state, &params, &self.slot_state[slot_index]);
        let retired_state = if preserved_state {
            std::mem::replace(&mut self.slot_state[slot_index], previous_state)
        } else {
            previous_state
        };
        self.slot_params[slot_index] = params;
        self.slot_costs[slot_index] = cost;
        self.param_glides.settle(slot_index);
        self.refresh_active_slots();
        if previous_params != params {
            self.reset_quiet();
        }
        if self.cost_units() == 0 {
            self.assigned_worker = None;
        }
        Some(BusChainSlot {
            params: if preserved_state {
                params
            } else {
                previous_params
            },
            state: retired_state,
            cost: if preserved_state { cost } else { previous_cost },
        })
    }

    pub(super) fn preserve_state_from(&mut self, previous: &mut Self) {
        debug_assert_eq!(self.logical_bus_id, previous.logical_bus_id);
        let same_slots = self.slot_params == previous.slot_params;
        self.assigned_worker = previous.assigned_worker;
        self.render_hold_frames = previous.render_hold_frames;
        self.quiet_frames = if same_slots { previous.quiet_frames } else { 0 };
        for slot_index in 0..BUS_SLOTS_PER_BUS {
            if fx_bus_state_can_preserve(
                &previous.slot_state[slot_index],
                &self.slot_params[slot_index],
                &self.slot_state[slot_index],
            ) {
                std::mem::swap(
                    &mut previous.slot_state[slot_index],
                    &mut self.slot_state[slot_index],
                );
                land_loaded_delay_time(
                    &mut self.slot_state[slot_index],
                    &previous.slot_state[slot_index],
                );
            }
        }
        if self.cost_units() == 0 {
            self.assigned_worker = None;
        }
    }

    pub(super) fn cost_units(&self) -> u16 {
        self.slot_costs.iter().copied().sum()
    }

    /// The longest gap a Delay echo or a Glitch repeat leaves between hearing a hit and
    /// replaying it, so the chain keeps running until the replay comes out.
    fn longest_repeat_frames(&self, sample_rate: u32) -> u32 {
        let longest_ms = self
            .active_slot_indices
            .iter()
            .take(self.active_slot_count)
            .map(|&slot| match self.slot_params[slot] {
                FxBusParams::Delay { time_ms, .. } => time_ms,
                FxBusParams::Glitch { slice_ms, .. } => slice_ms,
                _ => 0.0,
            })
            .fold(0.0_f32, f32::max);
        (longest_ms * sample_rate as f32 / 1000.0).ceil() as u32
    }

    /// Sets a live parameter; a level or gain glides over `glide_frames` of processed frames.
    pub(super) fn set_slot_param(
        &mut self,
        slot_index: usize,
        id: FxParamId,
        value: f32,
        glide_frames: u32,
    ) -> FxParamMutation {
        let Some(params) = self.slot_params.get_mut(slot_index) else {
            return FxParamMutation::Rejected;
        };
        self.param_glides
            .set(slot_index, params, id, value, glide_frames)
    }

    #[cfg(test)]
    pub(super) fn land_param_glides(&mut self) {
        self.param_glides.land(&mut self.slot_params);
    }

    pub(super) fn observe(
        &mut self,
        routed_input: f32,
        post_chain_output: f32,
        threshold: BusIdleThreshold,
        sample_rate: u32,
    ) {
        let amplitude = threshold.amplitude();
        if !(routed_input.is_finite()
            && post_chain_output.is_finite()
            && routed_input.abs() <= amplitude
            && post_chain_output.abs() <= amplitude)
        {
            self.reset_quiet();
            return;
        }
        let required_frames = u64::from(sample_rate).saturating_mul(250) / 1000;
        if required_frames == 0 {
            return;
        }
        self.quiet_frames = self
            .quiet_frames
            .saturating_add(1)
            .min(required_frames.min(u64::from(u32::MAX)) as u32);
        if u64::from(self.quiet_frames) >= required_frames {
            self.assigned_worker = None;
        }
    }

    pub(super) fn observe_render_hold(
        &mut self,
        input_present: bool,
        output_present: bool,
        hold_frames: u32,
    ) {
        if input_present || output_present {
            self.render_hold_frames = hold_frames;
        } else if self.render_hold_frames > 0 {
            self.render_hold_frames -= 1;
            if self.render_hold_frames == 0 {
                self.settle_idle_slots();
            }
        }
    }

    /// An idle chain skips its slots, so a Compressor would keep its last gain reduction until
    /// the next note, and a Delay line its older audio for a longer Time; they let go when the
    /// chain goes idle instead. A Duck follows its sidechain per block while idle.
    fn settle_idle_slots(&mut self) {
        for state in &mut self.slot_state {
            match state {
                FxBusState::Compressor { env } => *env = 0.0,
                FxBusState::Delay { cache, .. } => cache.forget_history(),
                _ => {}
            }
        }
    }

    pub(super) fn silence(&mut self) {
        for state in &mut self.slot_state {
            state.silence();
        }
    }

    pub(super) fn reset_quiet(&mut self) {
        self.quiet_frames = 0;
    }

    pub(super) fn is_active(&self) -> bool {
        self.render_hold_frames > 0
    }

    fn refresh_active_slots(&mut self) {
        let (active_slot_indices, active_slot_count) = active_slots(&self.slot_params);
        self.active_slot_indices = active_slot_indices;
        self.active_slot_count = active_slot_count;
    }
}

fn active_slots(params: &[FxBusParams; BUS_SLOTS_PER_BUS]) -> ([usize; BUS_SLOTS_PER_BUS], usize) {
    let mut indices = [0; BUS_SLOTS_PER_BUS];
    let mut count = 0;
    for (index, param) in params.iter().enumerate() {
        if !matches!(param, FxBusParams::None) {
            indices[count] = index;
            count += 1;
        }
    }
    (indices, count)
}
