//! An instrument slot's Vibrato: a sine LFO on every voice's pitch, restarted at Phase on each
//! note and faded in over Delay. Each voice keeps its own LFO and moves its pitch once per block,
//! on top of the slot's bend, through the path a bent voice takes. In Note mode the rate is a
//! note value on the tempo clock; with Phase Lock on every voice sits on the beat instead of
//! restarting, and Phase is its offset from the beat.

use super::scalar_param::{ScalarMutation, VibratoParamId};
use super::tempo_clock::Beat;
use crate::sine::sin_turns;
use serde::{Deserialize, Serialize};

pub const VIBRATO_DEPTH_CENTS_MAX: f32 = 100.0;
/// Rate is saved in hundredths of a hertz, as the FX Rate rows are.
pub const VIBRATO_RATE_CENTI_HZ: (f32, f32) = (50.0, 1200.0);
pub const VIBRATO_DELAY_MS_MAX: f32 = 2000.0;
pub const VIBRATO_PHASE_DEG_MAX: f32 = 360.0;
/// A Note rate in clock pulses, 1/32T to 1/1.
pub const VIBRATO_RATE_PULSES: (f32, f32) = (2.0, 96.0);
/// Clock pulses per beat over seconds per minute: a note of `p` pulses at `bpm` runs at
/// `bpm / (p * 2.5)` Hz.
const PULSE_MINUTE_SHARE: f32 = 2.5;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct VibratoConfig {
    pub enabled: bool,
    pub depth_cents: f32,
    #[serde(rename = "rateHz")]
    pub rate_centi_hz: f32,
    pub delay_ms: f32,
    pub phase_deg: f32,
    /// 0 plays Rate in Hz, 1 the note `rate_pulses` long on the tempo clock.
    pub rate_mode: u8,
    pub rate_pulses: f32,
    /// In Note mode, every voice on the beat rather than restarting at Phase.
    pub phase_lock: bool,
}

impl Default for VibratoConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            depth_cents: 20.0,
            rate_centi_hz: 550.0,
            delay_ms: 0.0,
            phase_deg: 0.0,
            rate_mode: 0,
            rate_pulses: 6.0,
            phase_lock: true,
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
            rate_mode: self.rate_mode.min(1),
            rate_pulses: self
                .rate_pulses
                .clamp(VIBRATO_RATE_PULSES.0, VIBRATO_RATE_PULSES.1),
            phase_lock: self.phase_lock,
        }
    }

    /// The rate every voice of the slot plays this block, read once per slot from the clock at
    /// the block's first frame: Rate as it is in Hz mode, the note at the clock's tempo in Note
    /// mode, clamped to the Hz range. A locked note snaps to the beat, at the tempo the clock's
    /// phase runs at; clamped, it only snaps a voice's first block and then runs free at the
    /// clamped rate, as no clamped note can sit on its grid.
    #[inline]
    pub(crate) fn block_rate(&self, beat: &Beat) -> VibratoRate {
        let (hz, on_beat) = self.rate_and_beat(beat);
        VibratoRate { hz, on_beat }
    }

    #[inline]
    fn rate_and_beat(&self, beat: &Beat) -> (f32, Option<BeatPhase>) {
        if self.rate_mode == 0 {
            return (self.rate_centi_hz * 0.01, None);
        }
        let (min, max) = (
            VIBRATO_RATE_CENTI_HZ.0 * 0.01,
            VIBRATO_RATE_CENTI_HZ.1 * 0.01,
        );
        if !self.phase_lock {
            let hz = beat.bpm / (self.rate_pulses * PULSE_MINUTE_SHARE);
            return (hz.clamp(min, max), None);
        }
        let pulses = f64::from(self.rate_pulses);
        let hz = (beat.phase_bpm / (pulses * f64::from(PULSE_MINUTE_SHARE))) as f32;
        let phase = (beat.pulse / pulses + f64::from(self.phase_deg / VIBRATO_PHASE_DEG_MAX))
            .rem_euclid(1.0) as f32;
        let clamped = hz.clamp(min, max);
        if clamped == hz {
            (hz, Some(BeatPhase::Every(phase)))
        } else {
            (clamped, Some(BeatPhase::First(phase)))
        }
    }

    pub(super) fn set(&mut self, param: VibratoParamId, value: f32) -> ScalarMutation {
        if !value.is_finite() {
            return ScalarMutation::Rejected;
        }
        let (field, value) = match param {
            VibratoParamId::Enabled => {
                let enabled = value >= 0.5;
                return changed(std::mem::replace(&mut self.enabled, enabled) != enabled);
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
            VibratoParamId::RateMode => {
                let mode = u8::from(value >= 0.5);
                return changed(std::mem::replace(&mut self.rate_mode, mode) != mode);
            }
            VibratoParamId::RatePulses => (
                &mut self.rate_pulses,
                value
                    .round()
                    .clamp(VIBRATO_RATE_PULSES.0, VIBRATO_RATE_PULSES.1),
            ),
            VibratoParamId::PhaseLock => {
                let lock = value >= 0.5;
                return changed(std::mem::replace(&mut self.phase_lock, lock) != lock);
            }
        };
        if field.to_bits() == value.to_bits() {
            return ScalarMutation::Unchanged;
        }
        *field = value;
        ScalarMutation::Changed
    }
}

fn changed(changed: bool) -> ScalarMutation {
    if changed {
        ScalarMutation::Changed
    } else {
        ScalarMutation::Unchanged
    }
}

/// Where a locked voice's LFO sits on the beat this block: every block while the note's rate
/// is in range, only on the voice's first block while it is clamped.
#[derive(Clone, Copy, Debug, PartialEq)]
enum BeatPhase {
    Every(f32),
    First(f32),
}

/// A slot's vibrato rate for one block, which each of its voices reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VibratoRate {
    hz: f32,
    on_beat: Option<BeatPhase>,
}

impl Default for VibratoRate {
    fn default() -> Self {
        VibratoConfig::default().block_rate(&Beat::DEFAULT)
    }
}

/// Every slot's vibrato rate for the block whose first frame the clock reads as `beat`; a slot
/// whose vibrato is off or at Depth 0 moves no voice, so it skips the clock.
pub(crate) fn block_rates(
    mods: &[super::runtime_state::InstrumentMod; super::types::INSTRUMENT_SLOT_COUNT],
    beat: &Beat,
) -> [VibratoRate; super::types::INSTRUMENT_SLOT_COUNT] {
    std::array::from_fn(|slot| {
        let config = &mods[slot].vibrato;
        if config.is_active() {
            config.block_rate(beat)
        } else {
            VibratoRate::default()
        }
    })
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
        rate: &VibratoRate,
        frames: usize,
        sample_rate: u32,
    ) -> f32 {
        let VibratoRate {
            hz: rate_hz,
            on_beat,
        } = *rate;
        match on_beat {
            Some(BeatPhase::Every(phase)) => self.phase = phase,
            Some(BeatPhase::First(phase)) if self.elapsed_frames == 0 => self.phase = phase,
            _ => {}
        }
        let delay_frames = self.delay_ms * 0.001 * sample_rate as f32;
        let fade = if delay_frames <= 0.0 {
            1.0
        } else {
            (self.elapsed_frames as f32 / delay_frames).min(1.0)
        };
        let offset = config.depth_cents * 0.01 * fade * sin_turns(self.phase);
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
    rate: &VibratoRate,
    voice: &mut VibratoVoice,
    frames: usize,
    sample_rate: u32,
) -> f32 {
    if config.is_active() {
        bend_st + voice.next_block_st(config, rate, frames, sample_rate)
    } else {
        bend_st
    }
}

#[cfg(test)]
mod tests;
