use super::state::{land_delay_time, FxBusState};
use super::{FxBusParams, PI};
use crate::synth::fx_param::{fx_param_range, ranged_fx_kind, FxParamId};
use crate::synth::fx_params::ClockSync;
use crate::synth::tempo_clock::{pulse_frames, pulse_hz, BlockTempo};

/// Where in its wave a locked LFO sits on the clock's grid: three quarters of a turn, the bottom
/// of the sine, so a locked Tremolo dips on the beat.
const LOCKED_GRID_TURNS: f64 = 0.75;

/// A bus slot's times and rates that follow the tempo clock, resolved once per block from its
/// params, so a param glide, which rewrites the params every frame, never overwrites them. A fixed
/// value passes straight through.
#[derive(Clone, Copy, Debug)]
pub(in crate::synth) struct SyncedRates {
    /// The Delay's Time, the Glitch's Slice or the Duck's Release.
    pub(in crate::synth) time_ms: f32,
    /// The LFO rate of a Tremolo, Vibrato, Chorus, Flanger, Filter LFO, Wah or Auto Pan.
    pub(in crate::synth) rate_hz: f32,
    /// Until the first block after its line was built or loaded, the slot lands its delay line on
    /// its Time instead of gliding there.
    fresh: bool,
}

impl SyncedRates {
    pub(in crate::synth) const FRESH: Self = Self {
        time_ms: 0.0,
        rate_hz: 0.0,
        fresh: true,
    };

    /// The slot's times and rates at the tempo clock's `bpm`.
    pub(in crate::synth) fn resolved(params: &FxBusParams, bpm: f32) -> Self {
        let kind = ranged_fx_kind(params);
        let time = |fixed: f32, sync: ClockSync, id: FxParamId| {
            if !sync.is_note() {
                return fixed;
            }
            let (min, max, _) = fx_param_range(kind, id).unwrap_or((0.0, f32::MAX, 0.0));
            // Frames at 1 kHz are milliseconds.
            pulse_frames(sync.pulses, bpm, 1_000).clamp(min, max)
        };
        let (time_ms, rate_hz) = match *params {
            FxBusParams::Delay {
                time_ms,
                time_mode,
                time_pulses,
                ..
            } => {
                let sync = ClockSync {
                    mode: time_mode,
                    pulses: time_pulses,
                    lock: false,
                };
                (time(time_ms, sync, FxParamId::TimeMs), 0.0)
            }
            FxBusParams::Glitch {
                slice_ms,
                slice_sync,
                ..
            } => (time(slice_ms, slice_sync, FxParamId::SliceMs), 0.0),
            FxBusParams::Duck {
                release_ms,
                release_sync,
                ..
            } => (time(release_ms, release_sync, FxParamId::ReleaseMs), 0.0),
            _ => match lfo_rate(params) {
                Some((_, sync)) if sync.is_note() => {
                    let (min, max) = rate_range(params);
                    (0.0, pulse_hz(sync.pulses, bpm).clamp(min, max))
                }
                Some((rate_hz, _)) => (0.0, rate_hz),
                None => (0.0, 0.0),
            },
        };
        Self {
            time_ms,
            rate_hz,
            fresh: false,
        }
    }

    /// Resolves the slot at the clock's tempo for the next block; a fresh delay line lands on its
    /// Time.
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

    /// A locked note LFO takes its phase from the clock at the block's first frame and runs at
    /// the clock's phase tempo, so the next block starts where this one leaves off. While its
    /// note is faster or slower than its Rate row allows, it runs at that limit from where it is.
    pub(in crate::synth) fn lock_phase(
        &mut self,
        params: &FxBusParams,
        state: &mut FxBusState,
        tempo: &BlockTempo,
    ) {
        let Some((_, sync)) = lfo_rate(params).filter(|(_, sync)| sync.is_note() && sync.lock)
        else {
            return;
        };
        let (min, max) = rate_range(params);
        let hz = tempo.phase_hz(sync.pulses);
        if hz > f64::from(max) || hz < f64::from(min) {
            self.rate_hz = (hz as f32).clamp(min, max);
            return;
        }
        self.rate_hz = hz as f32;
        if let Some(phase) = state.lfo_phase_mut() {
            let turns = (tempo.cycle_turns(sync.pulses) + LOCKED_GRID_TURNS).fract();
            *phase = (2.0 * std::f64::consts::PI * turns) as f32 % (2.0 * PI);
        }
    }
}

/// An LFO slot's fixed Rate and the sync its Mode row picks.
fn lfo_rate(params: &FxBusParams) -> Option<(f32, ClockSync)> {
    match *params {
        FxBusParams::Tremolo {
            rate_hz, rate_sync, ..
        }
        | FxBusParams::ModDelay {
            rate_hz, rate_sync, ..
        }
        | FxBusParams::FilterLfo {
            rate_hz, rate_sync, ..
        }
        | FxBusParams::AutoPan {
            rate_hz, rate_sync, ..
        } => Some((rate_hz, rate_sync)),
        _ => None,
    }
}

/// The Rate row's range a note rate stays inside.
fn rate_range(params: &FxBusParams) -> (f32, f32) {
    fx_param_range(ranged_fx_kind(params), FxParamId::RateHz)
        .map_or((0.0, f32::MAX), |(min, max, _)| (min, max))
}

#[cfg(test)]
mod tests;
