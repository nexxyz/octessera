use super::super::super::dsp_config::BusIdleThreshold;
use super::super::super::fx::{follow_idle_source, FxBusState};
use super::super::super::fx_params::FxBusParams;
use super::super::super::types::BUS_SLOTS_PER_BUS;
use super::BusChainOwner;

/// A Vocoder on a silent bus runs its source's filters and envelopes, a third of its work.
const IDLE_VOCODER_COST: u16 = 3;

impl BusChainOwner {
    /// Lets the slots that listen to a source follow it over the `idle` frames; returns the cost
    /// of a Vocoder that did.
    pub(super) fn follow_idle_sources(
        &mut self,
        source_signal: &[Vec<f32>; BUS_SLOTS_PER_BUS],
        idle: std::ops::Range<usize>,
        sample_rate: u32,
    ) -> u16 {
        let mut cost = 0;
        for slot in self
            .active_slot_indices
            .iter()
            .take(self.active_slot_count)
            .copied()
        {
            let vocoder_listened = follow_idle_source(
                &mut self.slot_state[slot],
                &self.slot_params[slot],
                self.synced[slot].time_ms,
                &source_signal[slot][idle.clone()],
                sample_rate,
            );
            if vocoder_listened {
                cost += IDLE_VOCODER_COST;
            }
        }
        cost
    }

    /// The longest gap a Delay echo or a Glitch repeat leaves between hearing a hit and
    /// replaying it, so the chain keeps running until the replay comes out.
    pub(super) fn longest_repeat_frames(&self, sample_rate: u32) -> u32 {
        let longest_ms = self
            .active_slot_indices
            .iter()
            .take(self.active_slot_count)
            .map(|&slot| match self.slot_params[slot] {
                FxBusParams::Delay { .. } | FxBusParams::Glitch { .. } => self.synced[slot].time_ms,
                _ => 0.0,
            })
            .fold(0.0_f32, f32::max);
        (longest_ms * sample_rate as f32 / 1000.0).ceil() as u32
    }

    pub(in super::super) fn observe(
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

    pub(in super::super) fn observe_render_hold(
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
    /// chain goes idle instead. An FX that listens to a source goes on following it
    /// while idle.
    fn settle_idle_slots(&mut self) {
        for state in &mut self.slot_state {
            match state {
                FxBusState::Compressor { env } => *env = 0.0,
                FxBusState::Delay { cache, .. } => cache.forget_history(),
                _ => {}
            }
        }
    }

    pub(in super::super) fn reset_quiet(&mut self) {
        self.quiet_frames = 0;
    }

    pub(in super::super) fn is_active(&self) -> bool {
        self.render_hold_frames > 0
    }
}
