//! How an LFO locked to the tempo clock stays on its beat, where the clock puts it in its cycle.
//! The bus LFOs and every voice's instrument Vibrato share it: on the beat an LFO runs at the
//! clock's phase tempo and lands there each block; a change that moves it off its beat closes the
//! gap over a short glide instead of jumping, so the sound never steps.

use std::f32::consts::TAU;

/// How fast a locked LFO a change moved off its beat closes the gap: its rate gains the gap's
/// turns over this many seconds, as the clock folds a bar's drift. Within half a turn the glide
/// adds at most 2 Hz, and running round to a beat behind it, when that lands sooner than slowing,
/// adds up to 4 Hz; otherwise a beat behind the LFO slows it instead.
const CATCH_UP_SECONDS: f32 = 0.25;
/// The slowest a locked LFO ahead of its beat plays while the beat catches up, as a share of its
/// own rate, so it never stops.
const SLOWEST_SHARE: f32 = 0.25;
/// A gap this small lands in one go.
const CAUGHT_RADIANS: f32 = 0.01;

/// An LFO's hold on its beat: the one it was locked to last block, as its note in pulses and
/// its offset in turns, and whether a change moved it off the beat.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BeatLock {
    beat: Option<(f32, f32)>,
    catching_up: bool,
}

impl BeatLock {
    /// An LFO that is on `beat`, a note in pulses and an offset in turns, or not locked at all.
    pub(crate) const fn landed(beat: Option<(f32, f32)>) -> Self {
        Self {
            beat,
            catching_up: false,
        }
    }

    /// The rate a locked LFO on `beat`, a note in pulses and an offset in turns, runs this block,
    /// from its clock rate `hz` and the `range` its Rate row allows, and whether it lands on its
    /// beat now. `gap_radians` is how far the beat is ahead of the LFO, within half a turn either
    /// way, if the LFO is there to move. Past its range it runs at the limit from where it is;
    /// after a note, offset or lock change, or once back in range, it glides onto its beat,
    /// whichever way lands sooner.
    pub(crate) fn rate_hz(
        &mut self,
        beat: (f32, f32),
        hz: f32,
        (min, max): (f32, f32),
        gap_radians: Option<f32>,
    ) -> (f32, bool) {
        let moved = self.beat.replace(beat) != Some(beat);
        if hz > max || hz < min {
            self.catching_up = true;
            return (hz.clamp(min, max), false);
        }
        let Some(gap) = gap_radians else {
            return (hz, false);
        };
        self.catching_up |= moved;
        if !self.catching_up || gap.abs() <= CAUGHT_RADIANS {
            self.catching_up = false;
            (hz, true)
        } else {
            let gap = if gap < 0.0 && !lands_sooner_slowing(-gap, hz) {
                gap + TAU
            } else {
                gap
            };
            (
                (hz + gap / (TAU * CATCH_UP_SECONDS)).max(SLOWEST_SHARE * hz),
                false,
            )
        }
    }
}

/// Whether a locked LFO at `hz` that is `ahead` radians past its beat lands on it sooner by
/// slowing down, to no less than [`SLOWEST_SHARE`] of its rate, than by running ahead the rest of
/// the turn at up to 4 Hz more. Either way it lands within about a second and a half; a slow LFO
/// that a small Phase edit put a little ahead slows down rather than sweeping a whole cycle.
fn lands_sooner_slowing(ahead: f32, hz: f32) -> bool {
    let closing = (1.0 - SLOWEST_SHARE) * TAU * hz;
    let glide = closing * CATCH_UP_SECONDS;
    let gliding = |radians: f32| CATCH_UP_SECONDS * (radians / CAUGHT_RADIANS).max(1.0).ln();
    (ahead - glide).max(0.0) <= closing * (gliding(TAU - ahead) - gliding(ahead.min(glide)))
}

/// How far `target` is ahead of `phase`, both in a cycle `cycle` long, within half a cycle either
/// way.
#[inline]
pub(crate) fn phase_gap(target: f32, phase: f32, cycle: f32) -> f32 {
    let half = 0.5 * cycle;
    (target - phase + half).rem_euclid(cycle) - half
}

#[cfg(test)]
mod tests;
