use super::state::{land_delay_time, FxBusState};
use super::{FxBusParams, PI};
use crate::synth::beat_lock::{phase_gap, BeatLock};
use crate::synth::fx_param::{ranged_fx_kind, FxParamId};
use crate::synth::fx_param_ranges::fx_param_range;
use crate::synth::fx_params::{ClockSync, FxKind};
use crate::synth::tempo_clock::{pulse_frames, pulse_hz, Beat};

/// A bus slot's times and rates that follow the tempo clock, resolved once per block from its
/// params, so a param glide, which rewrites the params every frame, never overwrites them. A fixed
/// value passes straight through.
#[derive(Clone, Copy, Debug)]
pub(in crate::synth) struct SyncedRates {
    /// The Delay's Time, the Glitch's Slice or the Release of a Duck, Gate or Filter Follow.
    pub(in crate::synth) time_ms: f32,
    /// The LFO rate of a Tremolo, Vibrato, Chorus, Flanger, Filter LFO, Wah or Auto Pan.
    pub(in crate::synth) rate_hz: f32,
    /// Until the first block after its line was built or loaded, the slot lands its delay line on
    /// its Time instead of gliding there.
    fresh: bool,
    /// A locked LFO's hold on its beat.
    beat_lock: BeatLock,
}

impl SyncedRates {
    pub(in crate::synth) const FRESH: Self = Self {
        time_ms: 0.0,
        rate_hz: 0.0,
        fresh: true,
        beat_lock: BeatLock::landed(None),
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
            beat_lock: BeatLock::landed(locked_beat(params)),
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
            self.beat_lock = last.beat_lock;
        }
    }

    /// A locked note LFO takes its phase from the clock at the block's first frame and runs at
    /// the clock's phase tempo, so the next block starts where this one leaves off. While its
    /// note is faster or slower than its Rate row allows, it runs at that limit from where it is.
    /// After a Mode, note, Phase Lock or Phase change, or once back in range, it catches up with
    /// its beat over a short glide instead of jumping there; a Start or a load still lands it at
    /// once.
    pub(in crate::synth) fn lock_phase(
        &mut self,
        params: &FxBusParams,
        state: &mut FxBusState,
        beat: &Beat,
    ) {
        let Some((pulses, offset)) = locked_beat(params) else {
            self.beat_lock = BeatLock::landed(None);
            return;
        };
        let turns = (beat.cycle_turns(pulses) + f64::from(offset)).fract();
        let on_beat = (2.0 * std::f64::consts::PI * turns) as f32 % (2.0 * PI);
        let phase = state.lfo_phase_mut();
        let gap = phase
            .as_ref()
            .map(|phase| phase_gap(on_beat, **phase, 2.0 * PI));
        let hz = beat.phase_hz(pulses) as f32;
        let (rate_hz, lands) =
            self.beat_lock
                .rate_hz((pulses, offset), hz, rate_range(params), gap);
        self.rate_hz = rate_hz;
        if let Some(phase) = phase.filter(|_| lands) {
            *phase = on_beat;
        }
    }
}

/// The beat a locked note LFO sits on: its note in pulses and its Phase in turns, where in its
/// sine it is on the beat (0 the middle rising, a quarter the top, three quarters the bottom).
fn locked_beat(params: &FxBusParams) -> Option<(f32, f32)> {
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
    let rows = ClockRows::of(ranged_fx_kind(params));
    let mut params = *params;
    let Some((value, &mut sync)) = clock_sync_mut(&mut params) else {
        return ClockSynced::Fixed;
    };
    match rows {
        ClockRows::Time { ms, .. } => ClockSynced::Time(value, sync, ms),
        ClockRows::Rate => ClockSynced::Rate(value, sync),
        ClockRows::Fixed => ClockSynced::Fixed,
    }
}

/// The rows that put an FX kind on the tempo clock: a time's ms, Mode and note rows, an LFO's
/// Rate Mode, Rate Note, Phase Lock and Phase rows, or none. A new tempo-synced kind goes here
/// and in `clock_sync_mut`; its ranges and live edits follow from them.
#[derive(Clone, Copy)]
pub(in crate::synth) enum ClockRows {
    Time {
        ms: FxParamId,
        mode: FxParamId,
        pulses: FxParamId,
    },
    Rate,
    Fixed,
}

impl ClockRows {
    pub(in crate::synth) const fn of(kind: FxKind) -> Self {
        use FxParamId as P;
        match kind {
            FxKind::Delay => Self::Time {
                ms: P::TimeMs,
                mode: P::TimeMode,
                pulses: P::TimePulses,
            },
            FxKind::Glitch => Self::Time {
                ms: P::SliceMs,
                mode: P::SliceMode,
                pulses: P::SlicePulses,
            },
            FxKind::Duck | FxKind::Gate | FxKind::FilterFollow => Self::Time {
                ms: P::ReleaseMs,
                mode: P::ReleaseMode,
                pulses: P::ReleasePulses,
            },
            FxKind::Tremolo
            | FxKind::Vibrato
            | FxKind::Chorus
            | FxKind::Flanger
            | FxKind::FilterLfo
            | FxKind::Wah
            | FxKind::AutoPan => Self::Rate,
            FxKind::None
            | FxKind::Vocoder
            | FxKind::Reverb
            | FxKind::Saturator
            | FxKind::Distortion
            | FxKind::Bitcrusher
            | FxKind::Compressor
            | FxKind::Eq
            | FxKind::Vinyl => Self::Fixed,
        }
    }

    pub(in crate::synth) const fn is_mode(self, id: FxParamId) -> bool {
        match self {
            Self::Time { mode, .. } => mode as usize == id as usize,
            Self::Rate => matches!(id, FxParamId::RateMode),
            Self::Fixed => false,
        }
    }

    pub(in crate::synth) const fn is_pulses(self, id: FxParamId) -> bool {
        match self {
            Self::Time { pulses, .. } => pulses as usize == id as usize,
            Self::Rate => matches!(id, FxParamId::RatePulses),
            Self::Fixed => false,
        }
    }

    pub(in crate::synth) const fn is_rate(self) -> bool {
        matches!(self, Self::Rate)
    }

    /// Whether `id` is a row that sets the kind's `ClockSync`.
    pub(in crate::synth) const fn syncs(self, id: FxParamId) -> bool {
        self.is_mode(id)
            || self.is_pulses(id)
            || (self.is_rate() && matches!(id, FxParamId::PhaseLock | FxParamId::PhaseDeg))
    }
}

/// A slot's fixed time or rate and the sync that can put it on the tempo clock.
pub(in crate::synth) fn clock_sync_mut(params: &mut FxBusParams) -> Option<(f32, &mut ClockSync)> {
    match params {
        FxBusParams::Delay {
            time_ms, time_sync, ..
        } => Some((*time_ms, time_sync)),
        FxBusParams::Glitch {
            slice_ms,
            slice_sync,
            ..
        } => Some((*slice_ms, slice_sync)),
        FxBusParams::Duck {
            release_ms,
            release_sync,
            ..
        }
        | FxBusParams::Gate {
            release_ms,
            release_sync,
            ..
        }
        | FxBusParams::FilterFollow {
            release_ms,
            release_sync,
            ..
        } => Some((*release_ms, release_sync)),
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
        } => Some((*rate_hz, rate_sync)),
        FxBusParams::None
        | FxBusParams::Vocoder { .. }
        | FxBusParams::Reverb { .. }
        | FxBusParams::Saturator { .. }
        | FxBusParams::Distortion { .. }
        | FxBusParams::Bitcrusher { .. }
        | FxBusParams::Compressor { .. }
        | FxBusParams::Eq { .. }
        | FxBusParams::Vinyl { .. } => None,
    }
}

/// The Rate row's range a note rate stays inside.
fn rate_range(params: &FxBusParams) -> (f32, f32) {
    fx_param_range(ranged_fx_kind(params), FxParamId::RateHz)
        .map_or((0.0, f32::MAX), |(min, max, _)| (min, max))
}

#[cfg(test)]
mod tests;
