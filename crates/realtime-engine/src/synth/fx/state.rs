use super::algorithms::{
    comb_buffers, delay_line_state, glitch_state, land_delay_line, resident_zeros, DelayCache,
    EqChannelState, FilterLfoCache, ModDelayCache, ModDelayParams, ReverbInputGain, SaturatorCurve,
    VinylState, DELAY_MAX_MS,
};
use super::{BiquadState, FxBusParams};
use crate::synth::tempo_clock::pulse_frames;

#[derive(Clone, Debug)]
pub(in crate::synth) enum FxBusState {
    None,
    Tremolo {
        phase: f32,
    },
    Delay {
        buf: Vec<f32>,
        idx: usize,
        cache: DelayCache,
    },
    ModDelay {
        buf: Vec<f32>,
        idx: usize,
        phase: f32,
        cache: ModDelayCache,
    },
    FilterLfo {
        filt: BiquadState,
        phase: f32,
        cache: FilterLfoCache,
    },
    Duck {
        env: f32,
    },
    Bitcrusher {
        hold: u32,
        count: u32,
        last: f32,
    },
    Reverb {
        bufs: [Vec<f32>; 4],
        idxs: [usize; 4],
        lp: [f32; 4],
        input_gain: ReverbInputGain,
    },
    Glitch {
        buf: Vec<f32>,
        idx: usize,
        read: usize,
        remain: usize,
        slice: usize,
        repeating: bool,
        heard: usize,
        rng: u32,
        /// The next slice's length once it is rolled, near the end of this one; 0 before.
        next_slice: usize,
        next_repeating: bool,
        /// This repeat follows another, so it fades in from the input that followed the slice.
        seamless: bool,
        /// How much of that input a run of repeats has kept, just past the slice's end.
        after: usize,
    },
    AutoPan {
        phase: f32,
        pos: f32,
    },
    Compressor {
        env: f32,
    },
    Eq {
        channel: EqChannelState,
    },
    Vinyl(VinylState),
    Saturator(SaturatorCurve),
}

impl FxBusState {
    /// Clears the signal history a non-finite sample can leave behind, in place and without
    /// allocating.
    pub(in crate::synth) fn silence(&mut self) {
        match self {
            FxBusState::None
            | FxBusState::Tremolo { .. }
            | FxBusState::AutoPan { .. }
            | FxBusState::Saturator(..) => {}
            FxBusState::Delay { cache, .. } => cache.forget_history(),
            FxBusState::ModDelay { buf, .. } => buf.fill(0.0),
            FxBusState::Glitch {
                buf,
                remain,
                repeating,
                heard,
                next_slice,
                next_repeating,
                seamless,
                after,
                ..
            } => {
                buf.fill(0.0);
                (*remain, *repeating, *heard, *after) = (0, false, 0, 0);
                (*next_slice, *next_repeating, *seamless) = (0, false, false);
            }
            FxBusState::FilterLfo { filt, .. } => filt.clear_history(),
            FxBusState::Duck { env } | FxBusState::Compressor { env } => *env = 0.0,
            FxBusState::Bitcrusher { count, last, .. } => (*count, *last) = (0, 0.0),
            FxBusState::Reverb { bufs, lp, .. } => {
                for buf in bufs {
                    buf.fill(0.0);
                }
                *lp = [0.0; 4];
            }
            FxBusState::Eq { channel } => channel.clear_history(),
            FxBusState::Vinyl(state) => *state = VinylState::new(),
        }
    }
}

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

#[derive(Clone, Debug)]
pub(in crate::synth) enum MasterFxState {
    None,
    Compressor {
        env: f32,
    },
    Eq {
        left: Box<EqChannelState>,
        right: Box<EqChannelState>,
    },
    Vinyl(VinylState),
    Bitcrusher {
        count: [u32; 2],
        last: [f32; 2],
    },
    Saturator(SaturatorCurve),
}

impl MasterFxState {
    pub(in crate::synth) fn silence(&mut self) {
        match self {
            MasterFxState::None | MasterFxState::Saturator(..) => {}
            MasterFxState::Compressor { env } => *env = 0.0,
            MasterFxState::Eq { left, right } => {
                left.clear_history();
                right.clear_history();
            }
            MasterFxState::Vinyl(state) => *state = VinylState::new(),
            MasterFxState::Bitcrusher { count, last } => (*count, *last) = ([0; 2], [0.0; 2]),
        }
    }
}

pub(in crate::synth) fn fx_bus_state_from_params(
    params: &FxBusParams,
    sample_rate: u32,
) -> FxBusState {
    match params {
        FxBusParams::Delay { time_ms, .. } => delay_line_state(DELAY_MAX_MS, *time_ms, sample_rate),
        FxBusParams::Tremolo { .. } => FxBusState::Tremolo { phase: 0.0 },
        FxBusParams::ModDelay {
            rate_hz,
            depth_ms,
            base_ms,
            ..
        } => {
            let cache = ModDelayCache::new(
                &ModDelayParams {
                    rate_hz: *rate_hz,
                    depth_ms: *depth_ms,
                    base_ms: *base_ms,
                    feedback: 0.0,
                    mix: 0.0,
                },
                sample_rate,
            );
            FxBusState::ModDelay {
                buf: resident_zeros(cache.min_len),
                idx: 0,
                phase: 0.0,
                cache,
            }
        }
        FxBusParams::FilterLfo { kind, rate_hz, .. } => FxBusState::FilterLfo {
            filt: BiquadState::new(),
            phase: 0.0,
            cache: FilterLfoCache::new(*kind, *rate_hz, sample_rate),
        },
        FxBusParams::Duck { .. } => FxBusState::Duck { env: 0.0 },
        FxBusParams::Bitcrusher { .. } => FxBusState::Bitcrusher {
            hold: 1,
            count: 0,
            last: 0.0,
        },
        FxBusParams::Reverb { .. } => FxBusState::Reverb {
            bufs: comb_buffers(1, sample_rate),
            idxs: [0; 4],
            lp: [0.0; 4],
            input_gain: ReverbInputGain::default(),
        },
        FxBusParams::Glitch { .. } => glitch_state(sample_rate),
        FxBusParams::AutoPan { .. } => FxBusState::AutoPan {
            phase: 0.0,
            pos: 0.5,
        },
        FxBusParams::Compressor { .. } => FxBusState::Compressor { env: 0.0 },
        FxBusParams::Eq { .. } => FxBusState::Eq {
            channel: EqChannelState::new(),
        },
        FxBusParams::Vinyl { .. } => FxBusState::Vinyl(VinylState::new()),
        FxBusParams::Saturator { .. } => FxBusState::Saturator(SaturatorCurve::new()),
        FxBusParams::None | FxBusParams::Distortion { .. } => FxBusState::None,
    }
}

pub(in crate::synth) fn master_fx_state_from_params(params: &FxBusParams) -> MasterFxState {
    match params {
        FxBusParams::Compressor { .. } => MasterFxState::Compressor { env: 0.0 },
        FxBusParams::Eq { .. } => MasterFxState::Eq {
            left: Box::new(EqChannelState::new()),
            right: Box::new(EqChannelState::new()),
        },
        FxBusParams::Vinyl { .. } => MasterFxState::Vinyl(VinylState::new()),
        FxBusParams::Bitcrusher { .. } => MasterFxState::Bitcrusher {
            count: [0; 2],
            last: [0.0; 2],
        },
        FxBusParams::Saturator { .. } => MasterFxState::Saturator(SaturatorCurve::new()),
        FxBusParams::None
        | FxBusParams::Distortion { .. }
        | FxBusParams::Tremolo { .. }
        | FxBusParams::Delay { .. }
        | FxBusParams::ModDelay { .. }
        | FxBusParams::FilterLfo { .. }
        | FxBusParams::Reverb { .. }
        | FxBusParams::Glitch { .. }
        | FxBusParams::AutoPan { .. }
        | FxBusParams::Duck { .. } => MasterFxState::None,
    }
}

pub(in crate::synth) fn fx_bus_state_matches_params(
    state: &FxBusState,
    params: &FxBusParams,
) -> bool {
    matches!(
        (state, params),
        (FxBusState::None, FxBusParams::None)
            | (FxBusState::Saturator(..), FxBusParams::Saturator { .. })
            | (FxBusState::None, FxBusParams::Distortion { .. })
            | (FxBusState::Tremolo { .. }, FxBusParams::Tremolo { .. })
            | (FxBusState::Delay { .. }, FxBusParams::Delay { .. })
            | (FxBusState::ModDelay { .. }, FxBusParams::ModDelay { .. })
            | (FxBusState::FilterLfo { .. }, FxBusParams::FilterLfo { .. })
            | (FxBusState::Duck { .. }, FxBusParams::Duck { .. })
            | (
                FxBusState::Bitcrusher { .. },
                FxBusParams::Bitcrusher { .. }
            )
            | (FxBusState::Reverb { .. }, FxBusParams::Reverb { .. })
            | (FxBusState::Glitch { .. }, FxBusParams::Glitch { .. })
            | (FxBusState::AutoPan { .. }, FxBusParams::AutoPan { .. })
            | (
                FxBusState::Compressor { .. },
                FxBusParams::Compressor { .. }
            )
            | (FxBusState::Eq { .. }, FxBusParams::Eq { .. })
            | (FxBusState::Vinyl(..), FxBusParams::Vinyl { .. })
    )
}

pub(in crate::synth) fn fx_bus_state_can_preserve(
    previous: &FxBusState,
    params: &FxBusParams,
    prepared: &FxBusState,
) -> bool {
    if !fx_bus_state_matches_params(previous, params) {
        return false;
    }
    match (previous, prepared) {
        (FxBusState::Delay { buf: previous, .. }, FxBusState::Delay { buf: next, .. })
        | (FxBusState::ModDelay { buf: previous, .. }, FxBusState::ModDelay { buf: next, .. }) => {
            previous.len() >= next.len()
        }
        _ => true,
    }
}

/// Sets a delay line to `time_ms` at once instead of gliding there, as a load lands one.
pub(in crate::synth) fn land_delay_time(line: &mut FxBusState, time_ms: f32, sample_rate: u32) {
    if let FxBusState::Delay { buf, idx, cache } = line {
        land_delay_line(buf, *idx, cache, &DelayCache::new(time_ms, sample_rate));
    }
}

pub(in crate::synth) fn master_fx_state_matches_params(
    state: &MasterFxState,
    params: &FxBusParams,
) -> bool {
    matches!(
        (state, params),
        (MasterFxState::None, FxBusParams::None)
            | (MasterFxState::Saturator(..), FxBusParams::Saturator { .. })
            | (MasterFxState::None, FxBusParams::Distortion { .. })
            | (
                MasterFxState::Compressor { .. },
                FxBusParams::Compressor { .. }
            )
            | (MasterFxState::Eq { .. }, FxBusParams::Eq { .. })
            | (MasterFxState::Vinyl(..), FxBusParams::Vinyl { .. })
            | (
                MasterFxState::Bitcrusher { .. },
                FxBusParams::Bitcrusher { .. }
            )
    )
}
