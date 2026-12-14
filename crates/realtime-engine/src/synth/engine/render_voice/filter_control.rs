//! A voice's filter at control rate: the cutoff and Q the envelope, CC74, CC71 and key tracking
//! set, and the glide that moves a voice's CC position between blocks.

use super::*;

/// Filter cutoff follows its envelope at control rate: a new cutoff and coefficient set every
/// `FILTER_CONTROL_FRAMES` samples (about 0.3 ms) instead of a `sin`/`cos` pair every sample.
pub(super) const FILTER_CONTROL_FRAMES: u8 = 16;

/// `cutoff_cc` and `resonance_cc` are the CC74 and CC71 targets and the step each update glides
/// towards them.
pub(super) fn control_rate_filter(
    cfg: &SynthVoiceRenderConfig,
    cutoff_cc: Option<(f32, f32)>,
    resonance_cc: Option<(f32, f32)>,
    v: &mut Voice,
    filt_env: f32,
    sample_rate: u32,
    dry: f32,
) -> f32 {
    if v.filter_control_countdown == 0 {
        let cutoff_cc =
            cutoff_cc.map(|(target, step)| glide_filter_cc(&mut v.filter_cc, target, step));
        let resonance_cc = resonance_cc
            .map(|(target, step)| glide_filter_cc(&mut v.filter_resonance_cc, target, step));
        let q = synth_voice_q(cfg, resonance_cc);
        let cutoff = synth_voice_cutoff(cfg, cutoff_cc, filt_env, v.filter_key_scale, sample_rate);
        v.filt.prepare(cfg.filter_kind, cutoff, q, sample_rate);
        v.filter_control_countdown = FILTER_CONTROL_FRAMES - 1;
    } else {
        v.filter_control_countdown -= 1;
    }
    v.filt.process_prepared(dry)
}

/// Moves `current` one control update towards `target`; a zero step, or a voice that has no CC
/// position yet, lands on the target at once.
pub(super) fn glide_filter_cc(current: &mut f32, target: f32, step: f32) -> f32 {
    let next = *current + step;
    *current = if step == 0.0 || !next.is_finite() || (step > 0.0) == (next >= target) {
        target
    } else {
        next
    };
    *current
}

/// The step each control-rate filter update of a `frames` block moves a voice's CC position
/// towards `target`; a voice without a position yet lands on it at once.
pub(super) fn filter_cc_step(current: &mut f32, target: Option<f32>, frames: usize) -> f32 {
    match target {
        Some(target) if current.is_finite() && *current != target => {
            (target - *current) * f32::from(FILTER_CONTROL_FRAMES) / frames.max(1) as f32
        }
        Some(target) => {
            *current = target;
            0.0
        }
        None => 0.0,
    }
}

pub(super) fn synth_voice_cutoff(
    cfg: &SynthVoiceRenderConfig,
    cutoff_cc: Option<f32>,
    filt_env: f32,
    key_scale: f32,
    sample_rate: u32,
) -> f32 {
    let cutoff_env = filter_env_cutoff_hz(cfg.filter_cutoff_hz, cfg.filter_env_amount, filt_env);
    let cutoff = match cutoff_cc {
        Some(cutoff_cc) => cutoff_env * key_scale * cc_cutoff_ratio(cutoff_cc),
        None => cutoff_env * key_scale,
    };
    cutoff.clamp(20.0, (sample_rate as f32 * 0.49).clamp(20.0, 20_000.0))
}

/// How far a full Filter Env Amount moves the cutoff, up or down.
pub(super) const FILTER_ENV_OCTAVES: f32 = 5.0;

/// The cutoff a filter envelope at `env` (0 to 1) moves `cutoff_hz` to: Env Amount sweeps in
/// octaves, so the same amount sounds the same at any cutoff.
pub(in crate::synth::engine) fn filter_env_cutoff_hz(
    cutoff_hz: f32,
    env_amount: f32,
    env: f32,
) -> f32 {
    cutoff_hz * (env_amount * env * FILTER_ENV_OCTAVES).exp2()
}

/// How far CC74 moves the cutoff from one end to the other.
const CC74_SPAN_OCTAVES: f32 = 7.0;

/// CC74 moves the patch's cutoff, its envelope and key tracking included, evenly in pitch around
/// it: 64 leaves it alone, 0 and 127 take it about three and a half octaves down or up.
pub(in crate::synth::engine) fn cc_cutoff_ratio(cutoff_cc: f32) -> f32 {
    ((cutoff_cc - 64.0 / 127.0) * CC74_SPAN_OCTAVES).exp2()
}

pub(super) fn synth_voice_q(cfg: &SynthVoiceRenderConfig, resonance_cc: Option<f32>) -> f32 {
    let resonance = resonance_cc.map_or(cfg.filter_resonance, |resonance_cc| resonance_cc * 100.0);
    0.5 + (resonance.clamp(0.0, 100.0) / 100.0) * 11.5
}
