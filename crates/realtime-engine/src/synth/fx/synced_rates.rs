use super::algorithms::DELAY_MAX_MS;
use super::state::{land_delay_time, FxBusState};
use super::FxBusParams;
use crate::synth::tempo_clock::pulse_frames;

/// A bus slot's times that follow the tempo clock, resolved once per block from its params, so a
/// param glide, which rewrites the params every frame, never overwrites them. A fixed Time passes
/// `time_ms` straight through.
#[derive(Clone, Copy, Debug)]
pub(in crate::synth) struct SyncedRates {
    pub(in crate::synth) time_ms: f32,
    /// Until the first block after its line was built or loaded, the slot lands its delay line on
    /// its Time instead of gliding there.
    fresh: bool,
}

impl SyncedRates {
    pub(in crate::synth) const FRESH: Self = Self {
        time_ms: 0.0,
        fresh: true,
    };

    /// The slot's times at the tempo clock's `bpm`.
    pub(in crate::synth) fn resolved(params: &FxBusParams, bpm: f32) -> Self {
        let time_ms = match *params {
            FxBusParams::Delay {
                time_ms,
                time_mode: 0,
                ..
            } => time_ms,
            // Frames at 1 kHz are milliseconds.
            FxBusParams::Delay { time_pulses, .. } => {
                pulse_frames(time_pulses, bpm, 1_000).clamp(1.0, DELAY_MAX_MS)
            }
            _ => 0.0,
        };
        Self {
            time_ms,
            fresh: false,
        }
    }

    /// Resolves the slot at `bpm` for the next block; a fresh delay line lands on its Time.
    pub(in crate::synth) fn follow(
        &mut self,
        params: &FxBusParams,
        state: &mut FxBusState,
        bpm: f32,
        sample_rate: u32,
    ) {
        let fresh = self.fresh;
        *self = Self::resolved(params, bpm);
        if fresh {
            land_delay_time(state, self.time_ms, sample_rate);
        }
    }
}
