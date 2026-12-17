//! An instrument slot's Unison: every note sounds Voices copies, spread evenly in pitch over
//! Detune cents between the outermost two, each starting at its own oscillator phase. The copies
//! are ordinary voices of the slot, so they count against its voice limit, and a steal takes a
//! note's copies together.

use super::scalar_param::ScalarMutation;
use serde::{Deserialize, Serialize};

pub const UNISON_VOICES_MAX: u8 = 4;
pub const UNISON_DETUNE_CENTS_MAX: f32 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UnisonConfig {
    pub voices: u8,
    pub detune_cents: f32,
}

impl Default for UnisonConfig {
    fn default() -> Self {
        Self {
            voices: 1,
            detune_cents: 12.0,
        }
    }
}

impl UnisonConfig {
    pub(super) fn clamped(self) -> Self {
        Self {
            voices: self.voices.clamp(1, UNISON_VOICES_MAX),
            detune_cents: self.detune_cents.clamp(0.0, UNISON_DETUNE_CENTS_MAX),
        }
    }

    pub(super) fn set_voices(&mut self, value: f32) -> ScalarMutation {
        if !value.is_finite() {
            return ScalarMutation::Rejected;
        }
        let voices = value.round().clamp(1.0, f32::from(UNISON_VOICES_MAX)) as u8;
        if self.voices == voices {
            return ScalarMutation::Unchanged;
        }
        self.voices = voices;
        ScalarMutation::Changed
    }

    pub(super) fn set_detune_cents(&mut self, value: f32) -> ScalarMutation {
        if !value.is_finite() {
            return ScalarMutation::Rejected;
        }
        let value = value.clamp(0.0, UNISON_DETUNE_CENTS_MAX);
        if self.detune_cents.to_bits() == value.to_bits() {
            return ScalarMutation::Unchanged;
        }
        self.detune_cents = value;
        ScalarMutation::Changed
    }

    /// The pitch offset of copy `copy` in cents: the copies sit evenly from -Detune/2 to
    /// +Detune/2, a single voice on the note.
    pub(super) fn copy_cents(&self, copy: usize) -> f32 {
        let voices = usize::from(self.voices.max(1));
        if voices == 1 {
            return 0.0;
        }
        self.detune_cents * (copy as f32 / (voices - 1) as f32 - 0.5)
    }
}

/// The oscillator phase, in turns, copy `copy` of `copies` starts at. Every render repeats, and
/// at Detune 0, where the copies never drift apart, 3 or 4 copies of a sine, saw, square,
/// triangle or default FM note come out within 1 dB of one voice, with none of its first 8
/// harmonics more than 3 dB down. Two copies at one pitch cannot have both: any pair of phases
/// that keeps a sine within 1 dB cuts its second harmonic by more than 8 dB, so a pair starts
/// nearly together and plays up to 3 dB louder.
pub(super) fn copy_phase(copy: usize, copies: usize) -> f32 {
    const PHASES: [[f32; 4]; 3] = [
        [0.0, 0.04, 0.0, 0.0],
        [0.0, 0.025, 0.35, 0.0],
        [0.0, 0.16, 0.17, 0.51],
    ];
    PHASES
        .get(copies.wrapping_sub(2))
        .and_then(|phases| phases.get(copy))
        .copied()
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_spread_evenly_over_the_detune_and_one_voice_stays_on_the_note() {
        let config = |voices| UnisonConfig {
            voices,
            detune_cents: 12.0,
        };
        assert_eq!(config(1).copy_cents(0), 0.0);
        assert_eq!([0, 1].map(|copy| config(2).copy_cents(copy)), [-6.0, 6.0]);
        assert_eq!(
            [0, 1, 2].map(|copy| config(3).copy_cents(copy)),
            [-6.0, 0.0, 6.0]
        );
        for (copy, expected) in [-6.0, -2.0, 2.0, 6.0].into_iter().enumerate() {
            assert!((config(4).copy_cents(copy) - expected).abs() < 1e-5);
        }
    }

    #[test]
    fn loaded_and_set_values_stay_in_range() {
        let clamped = UnisonConfig {
            voices: 9,
            detune_cents: 80.0,
        }
        .clamped();
        assert_eq!((clamped.voices, clamped.detune_cents), (4, 50.0));
        let mut config = UnisonConfig::default();
        assert_eq!(config.set_voices(3.0), ScalarMutation::Changed);
        assert_eq!(config.set_voices(0.0), ScalarMutation::Changed);
        assert_eq!(config.voices, 1);
        assert_eq!(config.set_voices(1.0), ScalarMutation::Unchanged);
        assert_eq!(config.set_detune_cents(f32::NAN), ScalarMutation::Rejected);
        assert_eq!(config.set_detune_cents(-3.0), ScalarMutation::Changed);
        assert_eq!(config.detune_cents, 0.0);
    }

    /// Two copies a phase `x` apart sum a harmonic `h` at `1 + cos(2 pi h x)` times two
    /// uncorrelated copies' power: no `x` keeps a sine within 1 dB without cutting the second harmonic by over 8 dB.
    #[test]
    fn two_copies_cannot_keep_both_the_level_and_the_second_harmonic() {
        let db = |h: f64, x: f64| 10.0 * (1.0 + (std::f64::consts::TAU * h * x).cos()).log10();
        for step in 0..10_000 {
            let x = f64::from(step) / 10_000.0;
            if db(1.0, x).abs() <= 1.0 {
                assert!(db(2.0, x) < -8.0, "{x}: {} dB", db(2.0, x));
            }
        }
    }

    #[test]
    fn copy_phases_are_distinct_and_the_first_starts_at_zero() {
        for copies in 2..=usize::from(UNISON_VOICES_MAX) {
            let phases: Vec<_> = (0..copies).map(|copy| copy_phase(copy, copies)).collect();
            assert_eq!(phases[0], 0.0);
            for (index, phase) in phases.iter().enumerate() {
                assert!((0.0..1.0).contains(phase));
                assert!(phases[..index].iter().all(|other| other != phase));
            }
        }
    }
}
