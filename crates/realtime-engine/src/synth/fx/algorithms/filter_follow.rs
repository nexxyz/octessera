use super::filter_lfo::FILTER_CONTROL_FRAMES;
use super::*;

/// Amount 100% moves the cutoff four octaves from Center at a full-scale source, as far as a
/// Filter LFO's Depth 100% sweeps from end to end.
const SWEEP_OCTAVES: f32 = 4.0;
/// A sweep this many octaves past the last coefficients gets new ones at the next quarter of the
/// control rate's step, so a hit at a short Attack does not click.
const FAST_OCTAVES: f32 = 0.1;
const FAST_CONTROL_FRAMES: u8 = FILTER_CONTROL_FRAMES / 4;
/// Added to the input, at -300 dB, so the filter's history settles there after the sound instead
/// of fading into denormals; the envelope stops at the same level.
const DENORMAL_GUARD: f32 = 1.0e-15;

pub(in crate::synth) struct FilterFollowParams {
    pub(in crate::synth) center_hz: f32,
    /// -1 closes the filter on a loud source, 1 opens it.
    pub(in crate::synth) amount: f32,
    pub(in crate::synth) q: f32,
    pub(in crate::synth) attack_ms: f32,
    pub(in crate::synth) release_ms: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::synth) struct FilterFollowState {
    filt: BiquadState,
    /// The source's loudness, rising over Attack and falling over Release.
    env: f32,
    /// How far from Center the prepared coefficients stand.
    octaves: f32,
    /// Counts the frames of one control step.
    control_frame: u8,
}

impl FilterFollowState {
    pub(in crate::synth) fn new() -> Self {
        Self {
            filt: BiquadState::new(),
            env: 0.0,
            octaves: 0.0,
            control_frame: 0,
        }
    }

    #[cfg(test)]
    pub(in crate::synth) fn heard(&self) -> f32 {
        self.env
    }

    pub(in crate::synth) fn silence(&mut self) {
        self.filt.clear_history();
        self.env = 0.0;
    }

    /// Moves the envelope one frame along on what the source does, whether its bus sounds or not.
    pub(in crate::synth) fn follow(
        &mut self,
        source: f32,
        attack_ms: f32,
        release_ms: f32,
        sample_rate: u32,
    ) {
        let x = source.abs().min(1.0) + DENORMAL_GUARD;
        let ms = if x > self.env { attack_ms } else { release_ms };
        self.env += (x - self.env) / (ms / 1000.0 * sample_rate as f32).max(1.0);
    }
}

/// A lowpass whose cutoff moves away from Center with the source's loudness. The loudness counts
/// by its square root, so a quiet source still moves it and a fading one lets it glide back.
pub(in crate::synth) fn process_filter_follow(
    state: &mut FilterFollowState,
    input: f32,
    params: &FilterFollowParams,
    source: f32,
    sample_rate: u32,
) -> f32 {
    state.follow(source, params.attack_ms, params.release_ms, sample_rate);
    if state.control_frame.is_multiple_of(FAST_CONTROL_FRAMES) {
        let octaves = SWEEP_OCTAVES * params.amount * state.env.sqrt();
        if state.control_frame == 0 || (octaves - state.octaves).abs() > FAST_OCTAVES {
            let cutoff = (params.center_hz * 2.0_f32.powf(octaves)).clamp(40.0, 18_000.0);
            state
                .filt
                .prepare(FilterType::Lowpass, cutoff, params.q, sample_rate);
            state.octaves = octaves;
        }
    }
    state.control_frame = (state.control_frame + 1) % FILTER_CONTROL_FRAMES;
    state
        .filt
        .process_prepared(input + DENORMAL_GUARD)
        .clamp(-1.5, 1.5)
}

#[cfg(test)]
mod tests;
