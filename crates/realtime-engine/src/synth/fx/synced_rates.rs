use super::state::{land_delay_time, FxBusState};
use super::{FxBusParams, PI};
use crate::synth::fx_param::{fx_param_range, ranged_fx_kind, FxParamId};
use crate::synth::fx_params::ClockSync;
use crate::synth::tempo_clock::{pulse_frames, pulse_hz, Beat};

/// Where in its wave a locked LFO sits on the clock's grid: three quarters of a turn, the bottom
/// of the sine, so a locked Tremolo dips on the beat.
const LOCKED_GRID_TURNS: f64 = 0.75;
/// How fast a locked LFO a change moved off its grid closes the gap: its rate gains the gap's
/// turns over this many seconds, so it glides back like the clock folds a bar's drift, without a
/// step in the sound.
const CATCH_UP_SECONDS: f32 = 0.25;
/// A gap this small lands in one go.
const CAUGHT_RADIANS: f32 = 0.01;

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
    /// The note pulses a locked LFO was on the grid of last block, None while it was not locked.
    locked_pulses: Option<f32>,
    /// A locked LFO a change moved off its grid catches up instead of jumping.
    catching_up: bool,
}

impl SyncedRates {
    pub(in crate::synth) const FRESH: Self = Self {
        time_ms: 0.0,
        rate_hz: 0.0,
        fresh: true,
        locked_pulses: None,
        catching_up: false,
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
                time_ms, time_sync, ..
            } => (time(time_ms, time_sync, FxParamId::TimeMs), 0.0),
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
            locked_pulses: locked_pulses(params),
            catching_up: false,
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
        let last = *self;
        *self = Self::resolved(params, bpm);
        if last.fresh {
            land_delay_time(state, self.time_ms, sample_rate);
        } else {
            self.locked_pulses = last.locked_pulses;
            self.catching_up = last.catching_up;
        }
    }

    /// A locked note LFO takes its phase from the clock at the block's first frame and runs at
    /// the clock's phase tempo, so the next block starts where this one leaves off. While its
    /// note is faster or slower than its Rate row allows, it runs at that limit from where it is.
    /// After a Mode, note or Phase Lock change, or once back in range, it catches up with its
    /// grid over a short glide instead of jumping there; a Start or a load still lands it at once.
    pub(in crate::synth) fn lock_phase(
        &mut self,
        params: &FxBusParams,
        state: &mut FxBusState,
        beat: &Beat,
    ) {
        let Some(pulses) = locked_pulses(params) else {
            self.locked_pulses = None;
            self.catching_up = false;
            return;
        };
        let moved = self.locked_pulses.replace(pulses) != Some(pulses);
        let (min, max) = rate_range(params);
        let hz = beat.phase_hz(pulses) as f32;
        if hz > max || hz < min {
            self.rate_hz = hz.clamp(min, max);
            self.catching_up = true;
            return;
        }
        self.rate_hz = hz;
        let Some(phase) = state.lfo_phase_mut() else {
            return;
        };
        let turns = (beat.cycle_turns(pulses) + LOCKED_GRID_TURNS).fract();
        let grid = (2.0 * std::f64::consts::PI * turns) as f32 % (2.0 * PI);
        self.catching_up |= moved;
        let gap = (grid - *phase + PI).rem_euclid(2.0 * PI) - PI;
        if !self.catching_up || gap.abs() <= CAUGHT_RADIANS {
            *phase = grid;
            self.catching_up = false;
        } else {
            self.rate_hz = (hz + gap / (2.0 * PI * CATCH_UP_SECONDS)).max(0.0);
        }
    }
}

/// The note pulses a locked note LFO sits on the grid of.
fn locked_pulses(params: &FxBusParams) -> Option<f32> {
    lfo_rate(params)
        .filter(|(_, sync)| sync.is_note() && sync.lock)
        .map(|(_, sync)| sync.pulses)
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
