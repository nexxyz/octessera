use super::inline_source_executor::SourceRenderOutput;
use super::mix_stage::{stage_mix_block, MixStageBlock, MixStageBus, MixStageContext};
use super::render_plan::RenderPlanRoute;
use super::render_samples::render_preview_sample_voices_block_into;
use super::render_voice::synth_voice_render::SynthSourceContext;
use super::sample_voice_renderer::SampleSourceContext;
use super::*;
use crate::simd::interleave_stereo;

impl SynthEngine {
    #[cfg(any(test, feature = "routing-tree-executor"))]
    /// The voices' view of every slot for the block starting at `frame`.
    pub(super) fn synth_source_context(&self, frame: u64) -> SynthSourceContext {
        SynthSourceContext {
            sample_rate: self.sample_rate,
            configs: self.instruments,
            render_configs: self.synth_render_configs,
            revisions: self.synth_render_revisions,
            mods: self.mods,
            level_ramps: self.instrument_param_glides.level_ramps,
            vibrato_rates: self.vibrato_rates_at(frame),
        }
    }

    /// Each slot's vibrato rate for the block starting at `frame`.
    pub(super) fn vibrato_rates_at(
        &self,
        frame: u64,
    ) -> [crate::synth::vibrato::VibratoRate; INSTRUMENT_SLOT_COUNT] {
        crate::synth::vibrato::block_rates(&self.mods, &self.tempo_clock.beat_at(frame))
    }

    pub fn next_sample(&mut self) -> f32 {
        let (l, r) = self.next_stereo_sample();
        (l + r) * 0.5
    }

    pub fn next_stereo_sample(&mut self) -> (f32, f32) {
        let (mut left, mut right) = ([0.0], [0.0]);
        let prepared = self.block_slot_scratch.prepare_output(1);
        debug_assert!(prepared);
        self.block_slot_frame_graph(1, &mut left, &mut right);
        (left[0], right[0])
    }

    /// The master stage of one frame: master FX and Global momentary FX while the master is
    /// active, the activity hold, master volume and the clamp; also returns whether it clipped.
    /// A non-finite frame comes out silent, counts as clipped and marks the FX state for reset.
    #[inline]
    fn finish_master_frame(
        &mut self,
        mut left: f32,
        mut right: f32,
        sources_active: bool,
    ) -> (f32, f32, bool) {
        let master_signal =
            self.signal_present(left, right) || sources_active || !self.momentary_fx.is_empty();
        if master_signal || self.master_activity_frames > 0 {
            (left, right) = self.apply_master_fx_slots(left, right);
            (left, right) =
                self.process_momentary_fx_target(MomentaryFxTarget::Global, left, right);
            if master_signal || self.signal_present(left, right) {
                self.master_activity_frames = self.fx_activity_hold_frames;
            } else {
                self.master_activity_frames = self.master_activity_frames.saturating_sub(1);
                if self.master_activity_frames == 0 {
                    self.release_master_gain_envelopes();
                }
            }
        }
        self.sample_clock = self.sample_clock.saturating_add(1);
        let left = left * self.master_volume;
        let right = right * self.master_volume;
        self.advance_master_gain_ramp();
        if !(left.is_finite() && right.is_finite()) {
            self.master_nonfinite = true;
            return (0.0, 0.0, true);
        }
        let clipped = left.abs().max(right.abs()) > 1.0;
        (left.clamp(-1.0, 1.0), right.clamp(-1.0, 1.0), clipped)
    }

    fn block_slot_frame_graph(
        &mut self,
        frames: usize,
        left_out: &mut [f32],
        right_out: &mut [f32],
    ) {
        let Some(mut executor) = self.block_slot_scratch.inline_source_executor.take() else {
            left_out[..frames].fill(0.0);
            right_out[..frames].fill(0.0);
            return;
        };
        if !self.voice_pools_home() || !executor.prepare(frames) {
            self.block_slot_scratch.inline_source_executor = Some(executor);
            left_out[..frames].fill(0.0);
            right_out[..frames].fill(0.0);
            return;
        }
        self.advance_instrument_param_glides(frames);
        let vibrato_rates = self.vibrato_rates_at(self.sample_clock);
        let scratch = &mut self.block_slot_scratch;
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
        scratch.inline_source_executor = Some(executor);
        render_preview_sample_voices_block_into(
            &mut self.preview_sample_voices,
            frames,
            &mut scratch.preview_out,
            &mut scratch.preview_active,
            &mut self.pending_render_retired.preview_sample_voices,
        );
        left_out[..frames].fill(0.0);
        right_out[..frames].fill(0.0);
        if self.mix_inline_block(frames, left_out, right_out).is_err() {
            left_out[..frames].fill(0.0);
            right_out[..frames].fill(0.0);
            return;
        }
        self.finish_master_block(frames, left_out, right_out);
    }

    /// Mixes the rendered block through the shared mix stage as the owner of every instrument
    /// and bus; see `should_process_fx_buses` for when the buses run.
    fn mix_inline_block(
        &mut self,
        frames: usize,
        left: &mut [f32],
        right: &mut [f32],
    ) -> Result<(), ()> {
        const SLOT_WORKER: [u8; INSTRUMENT_SLOT_COUNT] = [0; INSTRUMENT_SLOT_COUNT];
        const BUS_WORKER: [u8; BUS_COUNT] = [0; BUS_COUNT];
        let process_buses = self.should_process_fx_buses();
        let bus_count = if process_buses {
            self.bus_mix.chains.len().min(BUS_COUNT)
        } else {
            0
        };
        let slot_route = std::array::from_fn(|slot| match self.slot_route[slot] {
            route if route > 0 && route <= bus_count => RenderPlanRoute::Bus(route - 1),
            _ => RenderPlanRoute::Direct,
        });
        let signals = self.signal_tap.selected();
        let measures_peaks = self.signal_tap.measures_peaks();
        let tempo = self.beat();
        let scratch = &mut self.block_slot_scratch;
        for buffer in scratch.bus_input.iter_mut().take(bus_count) {
            buffer[..frames].fill(0.0);
        }
        for frame in 0..frames {
            scratch.source_active[frame] = scratch.preview_active[frame]
                || (0..INSTRUMENT_SLOT_COUNT).any(|slot| {
                    scratch.sample_active[slot][frame] || scratch.synth_active[slot][frame]
                });
        }
        let mut buses: [Option<MixStageBus<'_>>; BUS_COUNT] = std::array::from_fn(|_| None);
        for (((lane, chain), bus_scratch), spread) in buses
            .iter_mut()
            .zip(&mut self.bus_mix.chains)
            .zip(&mut scratch.bus_chains)
            .zip(&mut self.bus_mix.output_spread_state)
            .take(bus_count)
        {
            *lane = Some(MixStageBus {
                chain,
                scratch: bus_scratch,
                spread,
            });
        }
        stage_mix_block(
            &MixStageContext {
                worker: 0,
                slot_worker: &SLOT_WORKER,
                bus_worker: &BUS_WORKER,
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
                signals,
                measures_peaks,
                signal_tap: self.signal_tap,
                tempo,
            },
            MixStageBlock {
                frames,
                slot_out: &scratch.slot_out,
                preview_out: &scratch.preview_out,
                bus_input: &mut scratch.bus_input,
                momentary_fx: &mut self.momentary_fx,
                retired_momentary_fx: &mut self.pending_render_retired.displaced_momentary_fx,
                left,
                right,
                source_active: &mut scratch.source_active,
                bus_active: &mut scratch.bus_active,
            },
            &mut buses,
        )?;
        for source in (bus_count..BUS_COUNT).map(SignalSource::Bus) {
            if measures_peaks {
                self.signal_tap.raise_peak(source, 0.0);
            }
            if signals.contains(source) {
                let silence = std::iter::repeat_n(0.0, frames);
                self.signal_tap
                    .publish_mono(source, silence, self.sample_rate);
            }
        }
        if process_buses {
            self.active_bus_activity_count = self
                .bus_mix
                .chains
                .iter()
                .filter(|chain| chain.is_active())
                .count();
        }
        if self.mixer_gain_ramps.mix_active() {
            self.advance_mix_gain_ramps(frames as u32);
        }
        Ok(())
    }

    /// Mixes one frame of instrument outputs and an active preview through the inline path.
    #[cfg(test)]
    pub(super) fn mix_frame_for_test(
        &mut self,
        slot_out: [f32; INSTRUMENT_SLOT_COUNT],
        preview: f32,
    ) -> (f32, f32) {
        let (mut left, mut right) = ([0.0], [0.0]);
        let prepared = self.block_slot_scratch.prepare_output(1);
        debug_assert!(prepared);
        let scratch = &mut self.block_slot_scratch;
        for (slot, sample) in slot_out.into_iter().enumerate() {
            scratch.slot_out[slot][0] = sample;
        }
        scratch.preview_out[0] = preview;
        scratch.preview_active[0] = true;
        self.mix_inline_block(1, &mut left, &mut right)
            .expect("inline mix");
        self.finish_master_block(1, &mut left, &mut right);
        (left[0], right[0])
    }

    /// The master stage over a mixed block, frame by frame.
    pub(super) fn finish_master_block(
        &mut self,
        frames: usize,
        left: &mut [f32],
        right: &mut [f32],
    ) {
        self.tempo_clock.advance_to(self.sample_clock);
        let bpm = self.tempo_clock.bpm();
        for fx in self
            .momentary_fx
            .iter_mut()
            .filter(|fx| fx.target == MomentaryFxTarget::Global)
        {
            fx.voice.follow_tempo(bpm);
        }
        let mut clipped = false;
        for frame in 0..frames {
            let sources_active = self.block_slot_scratch.source_active[frame]
                || self.block_slot_scratch.bus_active[frame];
            let frame_clipped;
            (left[frame], right[frame], frame_clipped) =
                self.finish_master_frame(left[frame], right[frame], sources_active);
            clipped |= frame_clipped;
        }
        self.output_clipped |= clipped;
        self.last_block_frames = frames;
        if self.master_cut != super::master_cut::MasterCut::Idle {
            self.finish_master_cut(&mut left[..frames], &mut right[..frames]);
        }
        self.recover_from_nonfinite_output();
    }

    /// Stop and Panic's dip; the FX tails are cleared once the master is silent. A released Play
    /// FX tail is retired, a held one keeps playing with its audio cleared; the routing-tree
    /// workers do the same for what they hold when they see the new cut generation.
    #[cold]
    fn finish_master_cut(&mut self, left: &mut [f32], right: &mut [f32]) {
        if !self.master_cut.apply(left, right) {
            return;
        }
        super::retired_state::cut_momentary_states(
            &mut self.momentary_fx,
            &mut self.pending_render_retired.displaced_momentary_fx,
        );
        self.silence_fx_history();
        #[cfg(feature = "routing-tree-executor")]
        {
            self.fx_cut_generation = self.fx_cut_generation.wrapping_add(1);
        }
    }

    /// An idle master skips its slots, so the compressor would keep its last gain reduction
    /// until the next note; it lets go when the master goes idle instead.
    #[cold]
    fn release_master_gain_envelopes(&mut self) {
        for state in &mut self.master_slot_state {
            if let MasterFxState::Compressor { env } = state {
                *env = 0.0;
            }
        }
    }

    #[inline]
    fn recover_from_nonfinite_output(&mut self) {
        if std::mem::take(&mut self.master_nonfinite) {
            self.silence_fx_state();
        }
    }

    /// Clears the master and bus FX history a cut or a non-finite frame left behind, ends the
    /// voices that went non-finite and retires the Play FX; the routing-tree workers do the same
    /// for what they hold when they see the new generation.
    #[cold]
    fn silence_fx_state(&mut self) {
        self.synth_voice_pool.end_poisoned_voices();
        self.sample_voice_pool.end_poisoned_voices();
        super::retired_state::retire_momentary_states(
            &mut self.momentary_fx,
            &mut self.pending_render_retired.displaced_momentary_fx,
        );
        self.silence_fx_history();
        #[cfg(feature = "routing-tree-executor")]
        {
            self.fx_silence_generation = self.fx_silence_generation.wrapping_add(1);
        }
    }

    fn silence_fx_history(&mut self) {
        for state in &mut self.master_slot_state {
            state.silence();
        }
        for chain in &mut self.bus_mix.chains {
            chain.silence();
        }
        for spread in &mut self.bus_mix.output_spread_state {
            spread.silence();
        }
    }

    /// Whether the output went over full scale before the master clamp since the last call.
    pub fn take_output_clipped(&mut self) -> bool {
        std::mem::take(&mut self.output_clipped)
    }

    pub fn render_interleaved_block(
        &mut self,
        frames: usize,
        left: &mut Vec<f32>,
        right: &mut Vec<f32>,
        out: &mut Vec<f32>,
    ) {
        left.resize(frames, 0.0);
        right.resize(frames, 0.0);
        out.resize(frames * 2, 0.0);
        for start in (0..frames).step_by(BLOCK_SLOT_SCRATCH_FRAMES) {
            let end = frames.min(start + BLOCK_SLOT_SCRATCH_FRAMES);
            let prepared = self.block_slot_scratch.prepare_output(end - start);
            debug_assert!(prepared);
            self.block_slot_frame_graph(end - start, &mut left[start..end], &mut right[start..end]);
        }
        interleave_stereo(left, right, out);
    }
}
