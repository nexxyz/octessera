//! The song's clock: which warped pulses a clock pulse plays, and when each sounds. In a beat of
//! 24 pulses the first eighth lasts `a / (a + b)` and the second `b / (a + b)`.

pub(super) const BEAT: u64 = 24;
pub(super) const BAR: u64 = 96;
/// How far apart an external clock's pulses come; its steps play on them.
pub(super) const CLOCKS_APART: Duration = Duration::from_millis(20);

use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum State {
    Stopped,
    Paused,
    Playing,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Song {
    pub(super) external: bool,
    pub(super) state: State,
    /// Play waits for an external clock's first pulse.
    pub(super) waits_for_clock: bool,
    pub(super) resync: bool,
    pub(super) pulse: u64,
    /// The first warped pulse still to play.
    pub(super) next_place: u64,
    pub(super) bpm: i32,
    pub(super) swing: (u8, u8),
    /// The swing the running beat started with.
    running: (u64, u64),
}

impl Song {
    pub(super) fn new(external: bool) -> Self {
        Self {
            external,
            state: State::Stopped,
            waits_for_clock: false,
            resync: false,
            pulse: 0,
            next_place: 0,
            bpm: 120,
            swing: (4, 4),
            running: (4, 4),
        }
    }

    /// Whether Play's first step came.
    pub(super) fn runs(&self) -> bool {
        self.state != State::Stopped && !self.waits_for_clock
    }

    /// Whether a press has steps to wait for; else it acts at once.
    pub(super) fn presses_wait(&self) -> bool {
        self.state == State::Playing && !self.waits_for_clock
    }

    pub(super) fn has_a_swing_to_come(&self) -> bool {
        self.running != (u64::from(self.swing.0), u64::from(self.swing.1))
    }

    pub(super) fn rewind(&mut self) {
        (self.pulse, self.next_place) = (0, 0);
        self.resync = false;
        self.waits_for_clock = false;
        self.take_swing();
    }

    /// Sync picks the clock. Leaving the external one ends what waits for it: the song starts with the
    /// next pulse, and no resync comes.
    pub(super) fn follow(&mut self, external: bool) {
        if !external {
            self.waits_for_clock = false;
            self.resync = false;
        }
        self.external = external;
    }

    /// An external clock's first pulse is the downbeat.
    pub(super) fn take_the_first_clock(&mut self) {
        self.rewind();
    }

    pub(super) fn count_pulse(&mut self) {
        self.pulse += 1;
        if self.pulse.is_multiple_of(BEAT) {
            self.take_swing();
        }
    }

    fn take_swing(&mut self) {
        self.running = (u64::from(self.swing.0), u64::from(self.swing.1));
    }

    /// When warped pulse `place` sounds, in pulses since Play as a fraction.
    pub(super) fn sounds_at(&self, place: u64) -> (u64, u64) {
        let (a, b) = self.running;
        let (beats, along) = (place / BEAT, place % BEAT);
        let half = BEAT / 2;
        let (first, second) = (along.min(half), along.saturating_sub(half));
        (
            beats * BEAT * (a + b) + 2 * a * first + 2 * b * second,
            a + b,
        )
    }

    /// Whether the clock pulse just counted plays warped pulse `place`: on the internal clock all
    /// that sounds before the next pulse, on an external one all that is due by now.
    pub(super) fn plays_now(&self, place: u64) -> bool {
        let (at, parts) = self.sounds_at(place);
        match self.external {
            true => at <= self.pulse * parts,
            false => at < (self.pulse + 1) * parts,
        }
    }

    /// How far apart the pulses of one call are.
    pub(super) fn pulse_nanos(&self) -> f64 {
        if self.external {
            return CLOCKS_APART.as_nanos() as f64;
        }
        60e9 / (BEAT as f64 * f64::from(self.bpm))
    }
}
