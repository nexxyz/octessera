//! How an LFO locked to the tempo clock stays on its grid, shared by the bus LFOs and every
//! voice's instrument Vibrato: on the grid it runs at the clock's phase tempo and lands there
//! each block; a change that moves it off its grid closes the gap over a short glide instead of
//! jumping, so the sound never steps.

use std::f32::consts::TAU;

/// How fast a locked LFO a change moved off its grid closes the gap: its rate gains the gap's
/// turns over this many seconds, as the clock folds a bar's drift. Within half a turn the glide
/// adds at most 2 Hz, and running round to a grid behind it, when that lands sooner than slowing,
/// adds up to 4 Hz; otherwise a grid behind the LFO slows it instead.
const CATCH_UP_SECONDS: f32 = 0.25;
/// The slowest a locked LFO ahead of its grid plays while the grid catches up, as a share of its
/// own rate, so it never stops.
const SLOWEST_SHARE: f32 = 0.25;
/// A gap this small lands in one go.
const CAUGHT_RADIANS: f32 = 0.01;

/// An LFO's hold on its grid: the grid it was locked to last block, as its note in pulses and
/// its offset from the beat in turns, and whether a change moved it off the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct GridLock {
    grid: Option<(f32, f32)>,
    catching_up: bool,
}

impl GridLock {
    /// An LFO that is on `grid`, a note in pulses and an offset in turns, or not locked at all.
    pub(crate) const fn landed(grid: Option<(f32, f32)>) -> Self {
        Self {
            grid,
            catching_up: false,
        }
    }

    /// The rate a locked LFO on `grid`, a note in pulses and an offset in turns, runs this block,
    /// from its clock rate `hz` and the `range` its Rate row allows, and whether it lands on its
    /// grid now. `gap_radians` is how far the grid is ahead of the LFO, within half a turn either
    /// way, if the LFO is there to move. Past its range it runs at the limit from where it is;
    /// after a note, offset or lock change, or once back in range, it glides onto its grid,
    /// whichever way lands sooner.
    pub(crate) fn rate_hz(
        &mut self,
        grid: (f32, f32),
        hz: f32,
        (min, max): (f32, f32),
        gap_radians: Option<f32>,
    ) -> (f32, bool) {
        let moved = self.grid.replace(grid) != Some(grid);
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

/// Whether a locked LFO at `hz` that is `ahead` radians past its grid lands on it sooner by
/// slowing down, to no less than [`SLOWEST_SHARE`] of its rate, than by running ahead the rest of
/// the turn at up to 4 Hz more. Either way it lands within about a second and a half; a slow LFO
/// that a small Phase edit put a little ahead slows down rather than sweeping a whole cycle.
fn lands_sooner_slowing(ahead: f32, hz: f32) -> bool {
    let closing = (1.0 - SLOWEST_SHARE) * TAU * hz;
    let glide = closing * CATCH_UP_SECONDS;
    let gliding = |radians: f32| CATCH_UP_SECONDS * (radians / CAUGHT_RADIANS).max(1.0).ln();
    (ahead - glide).max(0.0) <= closing * (gliding(TAU - ahead) - gliding(ahead.min(glide)))
}

/// How far `grid` is ahead of `phase`, both in a cycle `cycle` long, within half a cycle either
/// way.
#[inline]
pub(crate) fn grid_gap(grid: f32, phase: f32, cycle: f32) -> f32 {
    let half = 0.5 * cycle;
    (grid - phase + half).rem_euclid(cycle) - half
}

#[cfg(test)]
mod tests;
