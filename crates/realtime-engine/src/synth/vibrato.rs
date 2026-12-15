//! An instrument slot's Vibrato: a sine LFO on every voice's pitch, restarted at Phase on each
//! note and faded in over Delay. Each voice keeps its own LFO and moves its pitch once per block,
//! on top of the slot's bend, through the path a bent voice takes.

use super::scalar_param::{ScalarMutation, VibratoParamId};
use crate::sine::sin_turns;
use serde::{Deserialize, Serialize};

pub const VIBRATO_DEPTH_CENTS_MAX: f32 = 100.0;
/// Rate is saved in hundredths of a hertz, as the FX Rate rows are.
pub const VIBRATO_RATE_CENTI_HZ: (f32, f32) = (50.0, 1200.0);
pub const VIBRATO_DELAY_MS_MAX: f32 = 2000.0;
pub const VIBRATO_PHASE_DEG_MAX: f32 = 360.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VibratoConfig {
    pub enabled: bool,
    pub depth_cents: f32,
    #[serde(rename = "rateHz")]
    pub rate_centi_hz: f32,
    pub delay_ms: f32,
    pub phase_deg: f32,
}

impl Default for VibratoConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            depth_cents: 20.0,
            rate_centi_hz: 550.0,
            delay_ms: 0.0,
            phase_deg: 0.0,
        }
    }
}

impl VibratoConfig {
    /// Whether voices move their pitch at all; off or at Depth 0 they keep the plain path.
    #[inline(always)]
    pub(super) fn is_active(&self) -> bool {
        self.enabled && self.depth_cents > 0.0
    }

    /// The config with every value inside its range, as a loaded slot takes it.
    pub(super) fn clamped(self) -> Self {
        Self {
            enabled: self.enabled,
            depth_cents: self.depth_cents.clamp(0.0, VIBRATO_DEPTH_CENTS_MAX),
            rate_centi_hz: self
                .rate_centi_hz
                .clamp(VIBRATO_RATE_CENTI_HZ.0, VIBRATO_RATE_CENTI_HZ.1),
            delay_ms: self.delay_ms.clamp(0.0, VIBRATO_DELAY_MS_MAX),
            phase_deg: self.phase_deg.clamp(0.0, VIBRATO_PHASE_DEG_MAX),
        }
    }

    pub(super) fn set(&mut self, param: VibratoParamId, value: f32) -> ScalarMutation {
        if !value.is_finite() {
            return ScalarMutation::Rejected;
        }
        let (field, value) = match param {
            VibratoParamId::Enabled => {
                let enabled = value >= 0.5;
                if self.enabled == enabled {
                    return ScalarMutation::Unchanged;
                }
                self.enabled = enabled;
                return ScalarMutation::Changed;
            }
            VibratoParamId::DepthCents => (
                &mut self.depth_cents,
                value.clamp(0.0, VIBRATO_DEPTH_CENTS_MAX),
            ),
            VibratoParamId::RateHz => (
                &mut self.rate_centi_hz,
                value.clamp(VIBRATO_RATE_CENTI_HZ.0, VIBRATO_RATE_CENTI_HZ.1),
            ),
            VibratoParamId::DelayMs => (&mut self.delay_ms, value.clamp(0.0, VIBRATO_DELAY_MS_MAX)),
            VibratoParamId::PhaseDeg => {
                (&mut self.phase_deg, value.clamp(0.0, VIBRATO_PHASE_DEG_MAX))
            }
        };
        if field.to_bits() == value.to_bits() {
            return ScalarMutation::Unchanged;
        }
        *field = value;
        ScalarMutation::Changed
    }
}

/// One voice's vibrato LFO: where it is in its cycle, in turns, how long it has run, and the
/// Delay its note started with (a Delay edit reaches new notes only).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct VibratoVoice {
    phase: f32,
    elapsed_frames: u32,
    delay_ms: f32,
}

impl VibratoVoice {
    /// The LFO of a note starting now: at Phase, with Delay still to run.
    pub(super) fn start(config: &VibratoConfig) -> Self {
        Self {
            phase: config.phase_deg.clamp(0.0, VIBRATO_PHASE_DEG_MAX) / VIBRATO_PHASE_DEG_MAX,
            elapsed_frames: 0,
            delay_ms: config.delay_ms.clamp(0.0, VIBRATO_DELAY_MS_MAX),
        }
    }

    /// The pitch offset in semitones for the block starting now, then moves the LFO `frames` on.
    #[inline]
    pub(super) fn next_block_st(
        &mut self,
        config: &VibratoConfig,
        frames: usize,
        sample_rate: u32,
    ) -> f32 {
        let delay_frames = self.delay_ms * 0.001 * sample_rate as f32;
        let fade = if delay_frames <= 0.0 {
            1.0
        } else {
            (self.elapsed_frames as f32 / delay_frames).min(1.0)
        };
        let offset = config.depth_cents * 0.01 * fade * sin_turns(self.phase);
        let rate_hz = config.rate_centi_hz * 0.01;
        self.phase = (self.phase + rate_hz * frames as f32 / sample_rate as f32).fract();
        self.elapsed_frames = self.elapsed_frames.saturating_add(frames as u32);
        offset
    }
}

/// The pitch in semitones a voice plays this block: the slot's bend, plus its vibrato while on.
#[inline(always)]
pub(super) fn voice_pitch_st(
    bend_st: f32,
    config: &VibratoConfig,
    voice: &mut VibratoVoice,
    frames: usize,
    sample_rate: u32,
) -> f32 {
    if config.is_active() {
        bend_st + voice.next_block_st(config, frames, sample_rate)
    } else {
        bend_st
    }
}

#[cfg(test)]
mod tests;
