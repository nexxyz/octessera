//! One part of a layer, its behavior or its scan line: where its steps count from, the one it takes
//! next, and where it stands still.

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Part {
    origin: i64,
    pub(super) number: u64,
    /// The first warped pulse it has not played, since it is paused there.
    stood: Option<u64>,
}

impl Part {
    pub(super) fn is_paused(&self) -> bool {
        self.stood.is_some()
    }

    /// How far off its next step is, from `place` or from where it stands.
    pub(super) fn left(&self, len: u64, place: u64) -> i64 {
        let next = self.origin + (self.number * len) as i64;
        next - self.stood.unwrap_or(place) as i64
    }

    pub(super) fn is_due(&self, len: u64, place: u64) -> bool {
        !self.is_paused() && self.left(len, place) == 0
    }

    /// Where it would be had it always had steps of `len` from its own start.
    pub(super) fn count(&mut self, len: u64, place: u64) {
        let run = self.stood.unwrap_or(place) as i64 - self.origin;
        self.number = u64::try_from(run).unwrap_or(0).div_ceil(len);
    }

    pub(super) fn pause(&mut self, place: u64) {
        self.stood.get_or_insert(place);
    }

    pub(super) fn go_on(&mut self, place: u64) {
        if let Some(stood) = self.stood.take() {
            self.origin += place as i64 - stood as i64;
        }
    }

    pub(super) fn start_over(&mut self, place: u64) {
        (self.origin, self.number, self.stood) = (place as i64, 0, None);
    }

    pub(super) fn go_with_the_song(&mut self) {
        (self.origin, self.stood) = (0, None);
    }

    pub(super) fn step(&mut self) {
        self.number += 1;
    }

    /// A single step leaves the next one the time it had.
    pub(super) fn step_by_hand(&mut self, len: u64) {
        self.number += 1;
        self.origin -= len as i64;
    }

    /// Takes step `number` next, at the time it had.
    pub(super) fn go_to(&mut self, number: u64, len: u64) {
        self.origin += (self.number * len) as i64 - (number * len) as i64;
        self.number = number;
    }

    /// Stop and Play put it at the top; a paused one stays paused there.
    pub(super) fn rewind(&mut self) {
        (self.origin, self.number) = (0, 0);
        self.stood = self.stood.map(|_| 0);
    }
}
