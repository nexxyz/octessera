use super::super::super::super::types::{BUS_COUNT, INSTRUMENT_SLOT_COUNT};
use super::super::super::bus_chain_owner::BusChainOwner;
use super::super::super::inline_source_executor::SourceRenderOutput;
use super::super::super::mix_stage::{
    stage_mix_block, MixStageBlock, MixStageBus, MixStageContext,
};
use super::super::super::render_samples::render_preview_sample_voices_block_into;
use super::super::super::render_voice::synth_voice_render::SynthSourceContext;
use super::super::super::sample_voice_renderer::SampleSourceContext;
use super::super::super::{SynthEngine, BLOCK_SLOT_SCRATCH_FRAMES};
use super::super::plan::RoutingTreePlan;
use super::super::validation::valid_render_plan;

impl SynthEngine {
    pub(in crate::synth::engine) fn render_routing_tree_block_for_test(
        &mut self,
        frames: usize,
        left: &mut [f32],
        right: &mut [f32],
    ) -> bool {
        let plan = RoutingTreePlan::from_render_plan(&self.render_plan);
        self.render_routing_tree_block_with_plan(plan, frames, left, right)
    }

    pub(in crate::synth::engine) fn render_routing_tree_block_with_plan_for_test(
        &mut self,
        plan: RoutingTreePlan,
        frames: usize,
        left: &mut [f32],
        right: &mut [f32],
    ) -> bool {
        self.render_routing_tree_block_with_plan(plan, frames, left, right)
    }

    fn render_routing_tree_block_with_plan(
        &mut self,
        plan: RoutingTreePlan,
        frames: usize,
        left: &mut [f32],
        right: &mut [f32],
    ) -> bool {
        if left.len() < frames || right.len() < frames || !valid_render_plan(self, &plan) {
            left.get_mut(..frames).unwrap_or(&mut []).fill(0.0);
            right.get_mut(..frames).unwrap_or(&mut []).fill(0.0);
            return false;
        }
        let Some(synth_counts) = super::active_counts_by_slot(&self.synth_voice_pool) else {
            left[..frames].fill(0.0);
            right[..frames].fill(0.0);
            return false;
        };
        let Some(sample_counts) = super::active_sample_counts_by_slot(&self.sample_voice_pool)
        else {
            left[..frames].fill(0.0);
            right[..frames].fill(0.0);
            return false;
        };
        let instrument_kinds = std::array::from_fn(|slot| self.slot_kind[slot]);
        let bus_costs = std::array::from_fn(|bus| {
            self.bus_mix
                .chains
                .get(bus)
                .map(BusChainOwner::cost_units)
                .unwrap_or(0)
        });
        if !self.routing_tree_scratch.prepare(frames)
            || !self.routing_tree_scratch.assign_workers(
                plan,
                instrument_kinds,
                synth_counts,
                sample_counts,
                bus_costs,
                self.bus_mix.chains.len(),
            )
        {
            left[..frames].fill(0.0);
            right[..frames].fill(0.0);
            return false;
        }
        if !self.block_slot_scratch.prepare_output(frames)
            || !self.render_block_sources_for_test(frames)
        {
            left[..frames].fill(0.0);
            right[..frames].fill(0.0);
            return false;
        }
        if !self.mix_routing_tree_workers(frames) {
            left[..frames].fill(0.0);
            right[..frames].fill(0.0);
            return false;
        }
        for frame in 0..frames {
            let scratch = &self.routing_tree_scratch;
            left[frame] = scratch.worker_left[0][frame] + scratch.worker_left[1][frame];
            right[frame] = scratch.worker_right[0][frame] + scratch.worker_right[1][frame];
        }
        self.finish_master_block(frames, left, right);
        true
    }

    /// Runs the shared mix stage once per worker over that worker's instruments and buses, the
    /// preview on the first worker, as the routing-tree owners hold them.
    fn mix_routing_tree_workers(&mut self, frames: usize) -> bool {
        static SILENT_PREVIEW: [f32; BLOCK_SLOT_SCRATCH_FRAMES] = [0.0; BLOCK_SLOT_SCRATCH_FRAMES];
        let bus_count = self.bus_mix.chains.len();
        let slot_worker = std::array::from_fn(|slot| {
            self.routing_tree_scratch
                .worker_for_slot(slot)
                .map_or(u8::MAX, |worker| worker as u8)
        });
        let mut bus_worker = [u8::MAX; BUS_COUNT];
        for (bus, worker) in bus_worker.iter_mut().enumerate().take(bus_count) {
            let Some(assigned) = self.routing_tree_scratch.worker_for_bus(bus) else {
                return false;
            };
            *worker = assigned as u8;
        }
        let slot_route = std::array::from_fn(|slot| self.render_plan.instrument_slots[slot].route);
        let tempo = self.beat();
        let scratch = &mut self.block_slot_scratch;
        render_preview_sample_voices_block_into(
            &mut self.preview_sample_voices,
            frames,
            &mut scratch.preview_out,
            &mut scratch.preview_active,
            &mut self.pending_render_retired.preview_sample_voices,
        );
        for frame in 0..frames {
            scratch.source_active[frame] = scratch.preview_active[frame]
                || (0..INSTRUMENT_SLOT_COUNT).any(|slot| {
                    scratch.sample_active[slot][frame] || scratch.synth_active[slot][frame]
                });
        }
        for worker in 0..2_u8 {
            for (slot, out) in self
                .routing_tree_scratch
                .worker_slot_out
                .iter_mut()
                .enumerate()
            {
                if slot_worker[slot] == worker {
                    out[..frames].copy_from_slice(&scratch.slot_out[slot][..frames]);
                } else {
                    out[..frames].fill(0.0);
                }
            }
            let mut buses: [Option<MixStageBus<'_>>; BUS_COUNT] = std::array::from_fn(|_| None);
            for (bus, (((lane, chain), bus_scratch), spread)) in buses
                .iter_mut()
                .zip(&mut self.bus_mix.chains)
                .zip(&mut scratch.bus_chains)
                .zip(&mut self.bus_mix.output_spread_state)
                .enumerate()
            {
                if bus_worker[bus] == worker {
                    *lane = Some(MixStageBus {
                        chain,
                        scratch: bus_scratch,
                        spread,
                    });
                }
            }
            let staged = stage_mix_block(
                &MixStageContext {
                    worker,
                    slot_worker: &slot_worker,
                    bus_worker: &bus_worker,
                    slot_route: &slot_route,
                    slot_volume: &self.slot_volume,
                    slot_pan_gains: &self.slot_pan_gains,
                    bus_volume: &self.bus_mix.volume,
                    bus_pan_gains: &self.bus_mix.pan_gains,
                    ramps: &self.mixer_gain_ramps,
                    bus_count,
                    sample_rate: self.sample_rate,
                    bus_idle_threshold: self.dsp_config.bus_idle_threshold,
                    fx_activity_hold_frames: self.fx_activity_hold_frames,
                    signals: Default::default(),
                    measures_peaks: false,
                    signal_tap: self.signal_tap,
                    tempo,
                },
                MixStageBlock {
                    frames,
                    slot_out: &self.routing_tree_scratch.worker_slot_out,
                    preview_out: if worker == 0 {
                        &scratch.preview_out
                    } else {
                        &SILENT_PREVIEW
                    },
                    bus_input: &mut self.routing_tree_scratch.bus_input,
                    momentary_fx: &mut self.momentary_fx,
                    retired_momentary_fx: &mut self.pending_render_retired.displaced_momentary_fx,
                    left: &mut self.routing_tree_scratch.worker_left[usize::from(worker)],
                    right: &mut self.routing_tree_scratch.worker_right[usize::from(worker)],
                    source_active: &mut scratch.source_active,
                    bus_active: &mut scratch.bus_active,
                },
                &mut buses,
            );
            if staged.is_err() {
                return false;
            }
        }
        self.active_bus_activity_count = self
            .bus_mix
            .chains
            .iter()
            .filter(|chain| chain.is_active())
            .count();
        if self.mixer_gain_ramps.mix_active() {
            self.advance_mix_gain_ramps(frames as u32);
        }
        true
    }

    pub(in crate::synth::engine) fn render_block_sources_for_test(
        &mut self,
        frames: usize,
    ) -> bool {
        if !self.voice_pools_home() || frames > BLOCK_SLOT_SCRATCH_FRAMES {
            return false;
        }
        let vibrato_rates = self.vibrato_rates_at(self.sample_clock);
        {
            let scratch = &mut self.block_slot_scratch;
            let executor = scratch
                .inline_source_executor
                .as_mut()
                .expect("inline source executor");
            if !executor.prepare(frames) {
                return false;
            }
            executor.render_sample_sources(
                frames,
                &mut self.sample_voice_pool,
                SampleSourceContext {
                    sample_rate: self.sample_rate,
                    mods: self.mods,
                    vibrato_rates,
                },
                SourceRenderOutput {
                    slot_out: &mut scratch.slot_out,
                    slot_active: &mut scratch.sample_active,
                    active_slots: &mut self.active_sample_slots,
                },
            );
        }
        let scratch = &mut self.block_slot_scratch;
        let executor = scratch
            .inline_source_executor
            .as_mut()
            .expect("inline source executor");
        executor.render_synth_sources(
            frames,
            self.sample_clock,
            &mut self.synth_voice_pool,
            &mut self.synth_voice_rings,
            SynthSourceContext {
                sample_rate: self.sample_rate,
                configs: self.instruments,
                render_configs: self.synth_render_configs,
                revisions: self.synth_render_revisions,
                mods: self.mods,
                level_ramps: self.instrument_param_glides.level_ramps,
                vibrato_rates,
            },
            SourceRenderOutput {
                slot_out: &mut scratch.slot_out,
                slot_active: &mut scratch.synth_active,
                active_slots: &mut self.active_synth_slots,
            },
        );
        true
    }
}
