//! Places inside a layer's step, counted exactly on the layer's warped clock: where a Delay and
//! each Retrig hit fall, and how far into its step something landed.

use crate::timing_units::LinkDelay;

/// Queue positions count warped pulses in this many parts, so every hit lands exactly: a Delay in
/// 24ths of a step, and the rest of the step split into up to nine even hits.
pub(super) const POSITIONS_PER_PULSE: u64 = 60_480;

/// Where on a layer's warped clock a step, or the rest of one, runs: from `start` up to `end`, in
/// queue positions, inside the step that starts at `step_start`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StepSpan {
    start: u64,
    step_start: u64,
    end: u64,
}

impl StepSpan {
    /// The span from warped pulse `start` to `end` of the step that starts at `step_start`.
    pub(super) fn of_pulses(start: u64, step_start: u64, end: u64) -> Self {
        Self {
            start: start * POSITIONS_PER_PULSE,
            step_start: step_start * POSITIONS_PER_PULSE,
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

    pub(super) fn start(self) -> u64 {
        self.start
    }

    /// The warped pulses the span starts and ends on.
    pub(super) fn pulses(self) -> (u64, u64) {
        (
            self.start.div_ceil(POSITIONS_PER_PULSE),
            self.end / POSITIONS_PER_PULSE,
        )
    }

    /// How far into its step the span starts.
    pub(super) fn start_offset(self) -> StepOffset {
        self.offset_of(self.start)
    }

    /// How far into the step `due` falls.
    pub(super) fn offset_of(self, due: u64) -> StepOffset {
        StepOffset {
            into: due - self.step_start,
            length: self.end - self.step_start,
        }
    }

    /// Where in this step something lands that landed `offset` into an earlier one.
    pub(super) fn at(self, offset: StepOffset) -> u64 {
        if offset.into == 0 || offset.length == 0 {
            return self.step_start;
        }
        self.step_start + offset.into * (self.end - self.step_start) / offset.length
    }
}

/// How far into its step something landed: `into` of the step's `length`, in queue positions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct StepOffset {
    into: u64,
    length: u64,
}
