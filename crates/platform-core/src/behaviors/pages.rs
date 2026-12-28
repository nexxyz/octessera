//! What a behavior that plays one page of a larger canvas at a time says of its pages, so Change At
//! and Prepare work the same for each of them.

/// The keys of the settings menu rows every behavior with pages lists: the page across, the page
/// up, and Prepare, which shows another page for editing than the one that plays.
pub const PAGE_X: &str = "pageX";
pub const PAGE_Y: &str = "pageY";
pub const PREPARE: &str = "prepare";

/// Pages are 1-based, across and up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pages {
    pub count: (usize, usize),
    /// The page scanning and direct steps play.
    pub playing: (usize, usize),
    /// The page Prepare shows and edits; none while it is off, where that is the one that plays.
    pub prepared: Option<(usize, usize)>,
    /// Whether the behavior turns its pages by itself.
    pub advances: bool,
}

impl Pages {
    /// The page the grid shows and presses edit.
    pub fn seen(&self) -> (usize, usize) {
        self.prepared.unwrap_or(self.playing)
    }

    /// `page`, or the nearest one on the canvas.
    pub fn fitted(&self, (x, y): (usize, usize)) -> (usize, usize) {
        (x.clamp(1, self.count.0), y.clamp(1, self.count.1))
    }
}
