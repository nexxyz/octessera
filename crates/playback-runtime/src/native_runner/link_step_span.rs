//! Places inside a layer's step, counted exactly on the layer's warped clock: where a Delay and
//! each Retrig hit fall.

use crate::timing_units::LinkDelay;

/// Queue positions count warped pulses in this many parts, so every hit lands exactly: a Delay in
/// 24ths of a step, and the rest of the step split into up to nine even hits.
pub(super) const POSITIONS_PER_PULSE: u64 = 60_480;

/// Where on a layer's warped clock a step, or the rest of one, runs: from `start` up to `end`, in
/// queue positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StepSpan {
    start: u64,
    end: u64,
}

impl StepSpan {
    /// The span from warped pulse `start` to `end`.
    pub(super) fn of_pulses(start: u64, end: u64) -> Self {
        Self {
            start: start * POSITIONS_PER_PULSE,
            end: end * POSITIONS_PER_PULSE,
        }
    }

    /// The places of an event with `delay` and `retrigger_count`: its Delay into the span, then
    /// the rest of the span split into one even hit for the event and each of its copies.
    pub(super) fn hits(self, delay: LinkDelay, retrigger_count: u8) -> impl Iterator<Item = u64> {
        let first = self.start + (self.end - self.start) * delay.twenty_fourths() / 24;
        let hits = u64::from(retrigger_count) + 1;
        let rest = self.end - first;
        (0..hits).map(move |hit| first + rest * hit / hits)
    }

    /// The time between the even hits of an event with `delay` and `retrigger_count`.
    pub(super) fn hit_gap(self, delay: LinkDelay, retrigger_count: u8) -> u64 {
        let first = self.start + (self.end - self.start) * delay.twenty_fourths() / 24;
        (self.end - first) / (u64::from(retrigger_count) + 1)
    }

    pub(super) fn start(self) -> u64 {
        self.start
    }

    pub(super) fn end(self) -> u64 {
        self.end
    }

    /// The warped pulses the span starts and ends on.
    pub(super) fn pulses(self) -> (u64, u64) {
        (
            self.start.div_ceil(POSITIONS_PER_PULSE),
            self.end / POSITIONS_PER_PULSE,
        )
    }
}
