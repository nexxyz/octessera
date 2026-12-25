use super::{GRID_HEIGHT, GRID_WIDTH};

/// A pad of a Sampler, Drum or MIDI Drum, 0-63: what Shape assigns a sample slot, a kit voice or
/// a MIDI note. Link plays each pad from one tile, 1:1, and this is the one place that says which.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Pad(u8);

impl Pad {
    pub(crate) fn of_tile(x: usize, y: usize) -> Self {
        Self((y.min(GRID_HEIGHT - 1) * GRID_WIDTH + x.min(GRID_WIDTH - 1)) as u8)
    }

    /// The tile that plays this pad, which its saved form and its LED are on.
    pub(crate) fn tile(self) -> (usize, usize) {
        (self.index() % GRID_WIDTH, self.index() / GRID_WIDTH)
    }

    pub(crate) fn index(self) -> usize {
        usize::from(self.0)
    }
}
