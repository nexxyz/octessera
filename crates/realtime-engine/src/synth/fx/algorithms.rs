use super::blend::crossfade;
use super::*;

mod comb_bank;
mod delay;
mod eq;
mod filter_follow;
mod filter_lfo;
mod gate;
mod vinyl;
mod vocoder;

#[cfg(test)]
mod bitcrusher_tests;
#[cfg(test)]
mod compressor_tests;
#[cfg(test)]
mod reverb_tests;

pub use comb_bank::REVERB_COMB_LENGTHS;
pub(in crate::synth) use comb_bank::{
    comb_bank_frame, comb_bank_step, comb_buffers, ReverbInputGain,
};
pub(in crate::synth) use delay::{delay_line_state, process_delay, DELAY_MAX_MS};
pub(super) use delay::{
    land_delay_line, process_mod_delay, DelayCache, ModDelayCache, ModDelayParams,
};
pub(super) use eq::{process_eq, process_eq_channel, EqChannelState, EqParams};
pub(super) use filter_follow::{process_filter_follow, FilterFollowParams, FilterFollowState};
pub(super) use filter_lfo::{process_filter_lfo, FilterLfoCache, FilterLfoParams};
pub(super) use gate::{process_gate, GateParams, GateState};
pub(in crate::synth) use vinyl::VinylState;
pub(super) use vinyl::{process_vinyl_mono_bus, process_vinyl_stereo, VinylParams};
pub(super) use vocoder::{process_vocoder, VocoderParams, VocoderState};

/// Below this Drive the saturator's curve is a straight line to within 0.01 %.
const SATURATOR_CLEAN_DRIVE: f32 = 0.01;
/// The longest Glitch slice; the slot's buffer holds one.
const GLITCH_MAX_SLICE_MS: f32 = 500.0;
/// Each repeated glitch slice fades in and out over this long, or a quarter of the slice.
const GLITCH_FADE_MS: f32 = 2.0;
/// Duck Threshold 0 still waits for the source to reach -60 dBFS.
const DUCK_MIN_THRESHOLD: f32 = 0.001;
/// At 1 bit the crusher keeps only the sign; below -60 dBFS it is silent.
const ONE_BIT_GATE: f32 = 0.001;

pub(super) struct DuckParams {
    pub(super) threshold: f32,
    pub(super) amount: f32,
    pub(super) attack_ms: f32,
    pub(super) release_ms: f32,
}

pub(super) struct CompressorParams {
    pub(super) threshold_db: f32,
    pub(super) ratio: f32,
    pub(super) attack_ms: f32,
    pub(super) release_ms: f32,
    pub(super) makeup_db: f32,
    pub(super) mix: f32,
}

/// The saturator's `1 / tanh(drive)`, worked out again only when Drive moves.
#[derive(Clone, Copy, Debug)]
pub(in crate::synth) struct SaturatorCurve {
    drive: f32,
    scale: f32,
}

impl SaturatorCurve {
    pub(in crate::synth) const fn new() -> Self {
        Self {
            drive: 0.0,
            scale: 1.0,
        }
    }

    fn scale(&mut self, drive: f32) -> f32 {
        if self.drive.to_bits() != drive.to_bits() {
            *self = Self {
                drive,
                scale: 1.0 / drive.tanh(),
            };
        }
        self.scale
    }
}

/// `tanh(x * drive) / tanh(drive)`: full scale stays full scale, and a Drive near 0 passes the
/// sound clean.
pub(super) fn process_saturator(
    curve: &mut SaturatorCurve,
    input: f32,
    drive: f32,
    mix: f32,
) -> f32 {
    let y = if drive < SATURATOR_CLEAN_DRIVE {
        input
    } else {
        (input * drive).tanh() * curve.scale(drive)
    };
    crossfade(input, y, mix)
}

/// Drive is the gain above unity into a hard clip at Clip, so Drive 0 passes the sound clean up
/// to Clip.
pub(super) fn process_distortion(input: f32, drive: f32, clip: f32, mix: f32) -> f32 {
    let y = (input * (1.0 + drive)).clamp(-clip, clip);
    crossfade(input, y, mix)
}

/// Chance is rolled once per slice, just before the fade at the end of the slice before. A hit
/// replays the last slice the buffer heard, and the buffer stops listening while it replays, so
/// hits in a row keep repeating that slice; a miss passes one slice through. Nothing repeats
/// before a whole slice has been heard. A run of repeats fades in from and out to the input; in
/// between, each repeat crossfades from the fade's worth of input that followed the slice into
/// the slice's own start, so the input never comes through mid-run.
pub(super) fn process_glitch(
    state: &mut FxBusState,
    input: f32,
    chance: f32,
    slice_ms: f32,
    mix: f32,
    sample_rate: u32,
) -> f32 {
    let FxBusState::Glitch {
        buf,
        idx,
        read,
        remain,
        slice,
        repeating,
        heard,
        rng,
        next_slice,
        next_repeating,
        seamless,
        after,
    } = state
    else {
        return input;
    };
    let len = buf.len();
    let fade = |slice: usize| glitch_fade(sample_rate).min(slice as f32 * 0.25);
    let mut roll_next = |remain: usize, repeating: bool| {
        let longest = len - glitch_fade(sample_rate).ceil() as usize;
        let next = ((slice_ms * sample_rate as f32 / 1000.0).round() as usize).clamp(1, longest);
        *rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let roll = ((*rng >> 8) as f32) / ((u32::MAX >> 8) as f32);
        let heard_by_then = if repeating { *heard } else { *heard + remain };
        let hit = roll < chance && heard_by_then >= next;
        (next, hit)
    };
    if *remain == 0 {
        if *next_slice == 0 {
            (*next_slice, *next_repeating) = roll_next(0, *repeating);
        }
        *seamless = *repeating && *next_repeating;
        (*slice, *repeating) = (*next_slice, *next_repeating);
        (*next_slice, *next_repeating) = (0, false);
        *read = (*idx + len - *slice) % len;
        *remain = *slice;
    }
    if *next_slice == 0 && *remain as f32 <= fade(*slice) + 1.0 {
        (*next_slice, *next_repeating) = roll_next(*remain, *repeating);
    }
    *remain -= 1;
    let wet = if *repeating {
        if *after < glitch_fade(sample_rate).ceil() as usize {
            buf[(*idx + *after) % len] = input;
            *after += 1;
        }
        let fade = fade(*slice).max(1.0);
        let played = *slice - *remain;
        let head = (played as f32 / fade).min(1.0);
        let tail = if *next_repeating {
            1.0
        } else {
            ((*remain + 1) as f32 / fade).min(1.0)
        };
        let repeat = buf[*read];
        *read = (*read + 1) % len;
        let from = if *seamless {
            buf[(*idx + played - 1) % len]
        } else {
            input
        };
        let faded_in = if head < 1.0 {
            from + (repeat - from) * head
        } else {
            repeat
        };
        if tail < 1.0 {
            input + (faded_in - input) * tail
        } else {
            faded_in
        }
    } else {
        buf[*idx] = input;
        *idx = (*idx + 1) % buf.len();
        *heard = heard.saturating_add(1);
        *after = 0;
        input
    };
    crossfade(input, wet, mix)
}

/// A zeroed buffer with every page written, so the audio thread never takes the page faults of
/// a lazily mapped allocation; the Pi locks memory only as it is first touched.
pub(in crate::synth) fn resident_zeros(len: usize) -> Vec<f32> {
    const PAGE_SAMPLES: usize = 4096 / std::mem::size_of::<f32>();
    let mut buf = vec![0.0; len];
    for sample in buf.iter_mut().step_by(PAGE_SAMPLES) {
        *sample = std::hint::black_box(0.0);
    }
    if let Some(last) = buf.last_mut() {
        *last = std::hint::black_box(0.0);
    }
    buf
}

fn glitch_fade(sample_rate: u32) -> f32 {
    GLITCH_FADE_MS * sample_rate as f32 / 1000.0
}

/// Holds the longest slice and the fade before it.
pub(super) fn glitch_state(sample_rate: u32) -> FxBusState {
    let longest = (GLITCH_MAX_SLICE_MS * sample_rate as f32 / 1000.0).ceil() as usize;
    FxBusState::Glitch {
        buf: resident_zeros(longest + glitch_fade(sample_rate).ceil() as usize),
        idx: 0,
        read: 0,
        remain: 0,
        slice: 1,
        repeating: false,
        heard: 0,
        rng: 0x1234_abcd,
        next_slice: 0,
        next_repeating: false,
        seamless: false,
        after: 0,
    }
}

/// Moves an FX that listens to a source along on what it hears while its own bus is silent and
/// skips its slots, so the next sound meets it as if it had run all along. `release_ms` is the
/// Release the slot plays, fixed or on the clock.
pub(in crate::synth) fn follow_idle_source(
    state: &mut FxBusState,
    params: &FxBusParams,
    release_ms: f32,
    source: &[f32],
    sample_rate: u32,
) {
    match (state, params) {
        (FxBusState::Duck { env }, FxBusParams::Duck { attack_ms, .. }) => {
            advance_idle_duck(env, *attack_ms, release_ms, source, sample_rate);
        }
        (
            FxBusState::Gate(gate),
            FxBusParams::Gate {
                threshold,
                attack_ms,
                ..
            },
        ) => {
            for sample in source {
                gate.follow(*sample, *threshold, *attack_ms, release_ms, sample_rate);
            }
        }
        (FxBusState::FilterFollow(filter), FxBusParams::FilterFollow { attack_ms, .. }) => {
            for sample in source {
                filter.follow(*sample, *attack_ms, release_ms, sample_rate);
            }
        }
        (
            FxBusState::Vocoder(vocoder),
            FxBusParams::Vocoder {
                attack_ms,
                release_ms,
                ..
            },
        ) => {
            for sample in source {
                vocoder.follow(*sample, *attack_ms, *release_ms, sample_rate);
            }
        }
        _ => {}
    }
}

/// Moves an idle bus's Duck envelope over the span of `source` toward its peak there, in one
/// step.
fn advance_idle_duck(
    env: &mut f32,
    attack_ms: f32,
    release_ms: f32,
    source: &[f32],
    sample_rate: u32,
) {
    let peak = source
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    let x = peak.min(1.0);
    let ms = if x > *env { attack_ms } else { release_ms };
    let coef = 1.0 / (ms / 1000.0 * sample_rate as f32).max(1.0);
    *env = x + (*env - x) * (1.0 - coef).powi(source.len() as i32);
}

pub(super) fn process_duck_source(
    state: &mut FxBusState,
    input: f32,
    params: DuckParams,
    source: f32,
    sample_rate: u32,
) -> f32 {
    let FxBusState::Duck { env } = state else {
        *state = FxBusState::Duck { env: 0.0 };
        return input;
    };
    let x = source.abs().min(1.0);
    let atk = (params.attack_ms / 1000.0 * sample_rate as f32).max(1.0);
    let rel = (params.release_ms / 1000.0 * sample_rate as f32).max(1.0);
    let coef = if x > *env { 1.0 / atk } else { 1.0 / rel };
    *env += (x - *env) * coef;
    let threshold = params.threshold.max(DUCK_MIN_THRESHOLD);
    let over = (2.0 * *env / threshold - 1.0).clamp(0.0, 1.0);
    input * (1.0 - params.amount * over)
}

pub(in crate::synth) fn process_bitcrusher(
    state: &mut FxBusState,
    input: f32,
    rate_div: u32,
    bits: u32,
    mix: f32,
) -> f32 {
    let FxBusState::Bitcrusher { hold, count, last } = state else {
        *state = FxBusState::Bitcrusher {
            hold: rate_div,
            count: 0,
            last: input,
        };
        return input;
    };
    *hold = rate_div;
    crush_sample(count, last, input, rate_div, bits, mix)
}

/// One channel of the bitcrusher: holds a sample for `rate_div` samples and quantizes it.
pub(in crate::synth) fn crush_sample(
    count: &mut u32,
    last: &mut f32,
    input: f32,
    rate_div: u32,
    bits: u32,
    mix: f32,
) -> f32 {
    if *count == 0 {
        *last = input;
    }
    *count = (*count + 1) % rate_div.max(1);
    let crushed = if bits <= 1 {
        if last.abs() < ONE_BIT_GATE {
            0.0
        } else {
            0.5_f32.copysign(*last)
        }
    } else {
        let half_levels = (1_u32 << bits.min(16)) as f32 * 0.5;
        (*last * half_levels).round() / half_levels
    };
    crossfade(input, crushed, mix)
}

pub(super) fn process_compressor(
    state: &mut FxBusState,
    input: f32,
    params: CompressorParams,
    sample_rate: u32,
) -> f32 {
    let FxBusState::Compressor { env } = state else {
        *state = FxBusState::Compressor { env: 0.0 };
        return input;
    };
    let gain = compressor_gain(env, input.abs(), &params, sample_rate);
    crossfade(input, input * gain, params.mix)
}

pub(super) fn compressor_gain(
    env: &mut f32,
    detector: f32,
    params: &CompressorParams,
    sample_rate: u32,
) -> f32 {
    let atk = (params.attack_ms / 1000.0 * sample_rate as f32).max(1.0);
    let rel = (params.release_ms / 1000.0 * sample_rate as f32).max(1.0);
    let coef = if detector > *env {
        1.0 / atk
    } else {
        1.0 / rel
    };
    *env += (detector - *env) * coef;

    let env_db = 20.0 * (*env).max(1.0e-10).log10();
    let reduction = if env_db > params.threshold_db {
        (env_db - params.threshold_db) * (1.0 - 1.0 / params.ratio.max(1.0))
    } else {
        0.0
    };
    10.0_f32.powf((-reduction + params.makeup_db) / 20.0)
}

pub(super) fn wrap_phase(mut phase: f32) -> f32 {
    while phase >= 2.0 * PI {
        phase -= 2.0 * PI;
    }
    while phase < 0.0 {
        phase += 2.0 * PI;
    }
    phase
}
