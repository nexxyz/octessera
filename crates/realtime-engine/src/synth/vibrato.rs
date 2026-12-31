//! An instrument slot's Vibrato: a sine LFO on every voice's pitch, restarted at Phase on each
//! note and faded in over Delay. Each voice keeps its own LFO and moves its pitch once per block,
//! on top of the slot's bend, through the path a bent voice takes. In Note mode the rate is a
//! note value on the tempo clock; with Phase Lock on every voice sits on the beat instead of
//! restarting, and Phase is its offset from the beat.

use super::beat_lock::{phase_gap, BeatLock};
use super::scalar_param::{ScalarMutation, VibratoParamId};
use super::tempo_clock::{pulse_hz, Beat};
use crate::sine::sin_turns;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

pub const VIBRATO_DEPTH_CENTS_MAX: f32 = 100.0;
/// Rate is saved in hundredths of a hertz, as the FX Rate rows are.
pub const VIBRATO_RATE_CENTI_HZ: (f32, f32) = (50.0, 1200.0);
pub const VIBRATO_DELAY_MS_MAX: f32 = 2000.0;
pub const VIBRATO_PHASE_DEG_MAX: f32 = 360.0;
/// A Note rate in clock pulses, 1/32T to 1/1.
pub const VIBRATO_RATE_PULSES: (f32, f32) = (2.0, 96.0);
/// The Rate range in Hz a Note rate stays inside.
const VIBRATO_RATE_HZ: (f32, f32) = (
    VIBRATO_RATE_CENTI_HZ.0 * 0.01,
    VIBRATO_RATE_CENTI_HZ.1 * 0.01,
);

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
    /// mode, inside the Hz range. A locked note gives the clock's phase tempo and where on the
    /// beat its voices belong, which each voice reaches through its own [`BeatLock`].
    #[inline]
    pub(crate) fn block_rate(&self, beat: &Beat) -> VibratoRate {
        if self.rate_mode == 0 {
            return VibratoRate::free(self.rate_centi_hz * 0.01);
        }
        if !self.phase_lock {
            let hz = pulse_hz(self.rate_pulses, beat.bpm);
            return VibratoRate::free(hz.clamp(VIBRATO_RATE_HZ.0, VIBRATO_RATE_HZ.1));
        }
        let offset = self.phase_deg / VIBRATO_PHASE_DEG_MAX;
        VibratoRate {
            hz: beat.phase_hz(self.rate_pulses) as f32,
            on_beat: Some(OnBeat {
                pulses: self.rate_pulses,
                offset,
                phase: (beat.cycle_turns(self.rate_pulses) + f64::from(offset)).fract() as f32,
            }),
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

/// Where a locked voice's LFO belongs on the beat this block, in turns, and the note and Phase
/// offset it is locked to.
#[derive(Clone, Copy, Debug, PartialEq)]
struct OnBeat {
    pulses: f32,
    offset: f32,
    phase: f32,
}

/// A slot's vibrato rate for one block, which each of its voices reads: a free rate, or a locked
/// note's clock rate, which may be out of range, and its place on the beat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VibratoRate {
    hz: f32,
    on_beat: Option<OnBeat>,
}

impl VibratoRate {
    const fn free(hz: f32) -> Self {
        Self { hz, on_beat: None }
    }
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

/// One voice's vibrato LFO: where it is in its cycle, in turns, how long it has run, the Delay
/// its note started with (a Delay edit reaches new notes only), and its hold on the beat.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct VibratoVoice {
    phase: f32,
    elapsed_frames: u32,
    delay_ms: f32,
    beat_lock: BeatLock,
}

impl VibratoVoice {
    /// The LFO of a note starting now: at Phase, with Delay still to run.
    pub(super) fn start(config: &VibratoConfig) -> Self {
        Self {
            phase: config.phase_deg.clamp(0.0, VIBRATO_PHASE_DEG_MAX) / VIBRATO_PHASE_DEG_MAX,
            elapsed_frames: 0,
            delay_ms: config.delay_ms.clamp(0.0, VIBRATO_DELAY_MS_MAX),
            beat_lock: BeatLock::landed(None),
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
        let rate_hz = self.locked_rate_hz(rate);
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

    /// The rate this voice plays this block. A locked voice starts on the beat and stays there;
    /// after a note, Phase, Mode or Phase Lock change, or once its note is back in range, it
    /// glides onto the beat as the bus LFOs do.
    #[inline]
    fn locked_rate_hz(&mut self, rate: &VibratoRate) -> f32 {
        let Some(OnBeat {
            pulses,
            offset,
            phase,
        }) = rate.on_beat
        else {
            if self.beat_lock != BeatLock::landed(None) {
                self.beat_lock = BeatLock::landed(None);
            }
            return rate.hz;
        };
        if self.elapsed_frames == 0 {
            self.beat_lock = BeatLock::landed(Some((pulses, offset)));
            self.phase = phase;
        }
        let gap = phase_gap(phase, self.phase, 1.0) * TAU;
        let (hz, lands) =
            self.beat_lock
                .rate_hz((pulses, offset), rate.hz, VIBRATO_RATE_HZ, Some(gap));
        if lands {
            self.phase = phase;
        }
        hz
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
mod note_rate_tests;
#[cfg(test)]
mod tests;
