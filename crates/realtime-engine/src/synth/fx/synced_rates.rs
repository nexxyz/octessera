use super::state::{land_delay_time, FxBusState};
use super::{FxBusParams, PI};
use crate::synth::fx_param::{ranged_fx_kind, FxParamId};
use crate::synth::fx_param_ranges::fx_param_range;
use crate::synth::fx_params::ClockSync;
use crate::synth::grid_lock::{grid_gap, GridLock};
use crate::synth::tempo_clock::{pulse_frames, pulse_hz, Beat};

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
    /// A locked LFO's hold on its grid.
    grid: GridLock,
}

impl SyncedRates {
    pub(in crate::synth) const FRESH: Self = Self {
        time_ms: 0.0,
        rate_hz: 0.0,
        fresh: true,
        grid: GridLock::landed(None),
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
        let (time_ms, rate_hz) = match clock_synced(params) {
            ClockSynced::Time(fixed, sync, id) => (time(fixed, sync, id), 0.0),
            ClockSynced::Rate(_, sync) if sync.is_note() => {
                let (min, max) = rate_range(params);
                (0.0, pulse_hz(sync.pulses, bpm).clamp(min, max))
            }
            ClockSynced::Rate(rate_hz, _) => (0.0, rate_hz),
            ClockSynced::Fixed => (0.0, 0.0),
        };
        Self {
            time_ms,
            rate_hz,
            fresh: false,
            grid: GridLock::landed(locked_grid(params)),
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
            self.grid = last.grid;
        }
    }

    /// A locked note LFO takes its phase from the clock at the block's first frame and runs at
    /// the clock's phase tempo, so the next block starts where this one leaves off. While its
    /// note is faster or slower than its Rate row allows, it runs at that limit from where it is.
    /// After a Mode, note, Phase Lock or Phase change, or once back in range, it catches up with
    /// its grid over a short glide instead of jumping there; a Start or a load still lands it at
    /// once.
    pub(in crate::synth) fn lock_phase(
        &mut self,
        params: &FxBusParams,
        state: &mut FxBusState,
        beat: &Beat,
    ) {
        let Some((pulses, offset)) = locked_grid(params) else {
            self.grid = GridLock::landed(None);
            return;
        };
        let turns = (beat.cycle_turns(pulses) + f64::from(offset)).fract();
        let grid = (2.0 * std::f64::consts::PI * turns) as f32 % (2.0 * PI);
        let phase = state.lfo_phase_mut();
        let gap = phase
            .as_ref()
            .map(|phase| grid_gap(grid, **phase, 2.0 * PI));
        let hz = beat.phase_hz(pulses) as f32;
        let (rate_hz, lands) = self
            .grid
            .rate_hz((pulses, offset), hz, rate_range(params), gap);
        self.rate_hz = rate_hz;
        if let Some(phase) = phase.filter(|_| lands) {
            *phase = grid;
        }
    }
}

/// The grid a locked note LFO sits on: its note in pulses and its Phase in turns, where in its
/// sine it is on the beat (0 the middle rising, a quarter the top, three quarters the bottom).
fn locked_grid(params: &FxBusParams) -> Option<(f32, f32)> {
    match clock_synced(params) {
        ClockSynced::Rate(_, sync) if sync.is_note() && sync.lock => {
            Some((sync.pulses, sync.phase_deg / 360.0))
        }
        _ => None,
    }
}

/// What of a slot follows the tempo clock: its Time (the fixed value, the sync its Mode row picks
/// and the row whose range a note time stays inside), its LFO Rate, or nothing.
enum ClockSynced {
    Time(f32, ClockSync, FxParamId),
    Rate(f32, ClockSync),
    Fixed,
}

fn clock_synced(params: &FxBusParams) -> ClockSynced {
    match *params {
        FxBusParams::Delay {
            time_ms, time_sync, ..
        } => ClockSynced::Time(time_ms, time_sync, FxParamId::TimeMs),
        FxBusParams::Glitch {
            slice_ms,
            slice_sync,
            ..
        } => ClockSynced::Time(slice_ms, slice_sync, FxParamId::SliceMs),
        FxBusParams::Duck {
            release_ms,
            release_sync,
            ..
        } => ClockSynced::Time(release_ms, release_sync, FxParamId::ReleaseMs),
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
        } => ClockSynced::Rate(rate_hz, rate_sync),
        FxBusParams::None
        | FxBusParams::Reverb { .. }
        | FxBusParams::Saturator { .. }
        | FxBusParams::Distortion { .. }
        | FxBusParams::Bitcrusher { .. }
        | FxBusParams::Compressor { .. }
        | FxBusParams::Eq { .. }
        | FxBusParams::Vinyl { .. } => ClockSynced::Fixed,
    }
}

/// The Rate row's range a note rate stays inside.
fn rate_range(params: &FxBusParams) -> (f32, f32) {
    fx_param_range(ranged_fx_kind(params), FxParamId::RateHz)
        .map_or((0.0, f32::MAX), |(min, max, _)| (min, max))
}

#[cfg(test)]
mod tests;
