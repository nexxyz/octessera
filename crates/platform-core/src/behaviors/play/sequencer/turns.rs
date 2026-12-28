//! Which page plays and which one is seen. The page that plays turns with Advance or by hand; the page
//! seen is the same one, or the one Prepare holds while the other goes on.

use super::levels::fitted;
use super::pages::stored_page;
use super::{SequencerState, TILE_COUNT};
use crate::behaviors::Pages;

impl SequencerState {
    pub(super) fn canvas(&self) -> Pages {
        let count = (self.pages_x, self.pages_y);
        Pages {
            count,
            playing: (self.page_x, self.page_y),
            prepared: self.prepared,
            advances: self.advance_steps > 0 && count != (1, 1),
        }
    }

    /// The page the grid shows and presses edit.
    pub(super) fn page_seen(&self) -> (usize, usize) {
        self.prepared.unwrap_or((self.page_x, self.page_y))
    }
}

/// Shows `page` for editing while the other goes on playing, or with none the one that plays.
pub(super) fn prepare(state: &mut SequencerState, page: Option<(usize, usize)>) {
    see(state, |state| state.prepared = page);
}

/// Turns the page seen under Prepare to `page`; without it a page is picked with `turn_page`.
pub(super) fn look_at(state: &mut SequencerState, page: (usize, usize)) {
    if state.prepared.is_some() {
        prepare(state, Some(state.canvas().fitted(page)));
    }
}

/// Brings every page the state names onto the canvas; on one of a single page Prepare ends.
pub(super) fn fit_pages(state: &mut SequencerState) {
    let pages = state.canvas();
    let due = pages.fitted(state.page_due);
    let several = pages.count != (1, 1);
    let prepared = pages.prepared.filter(|_| several);
    let prepared = prepared.map(|page| pages.fitted(page));
    turn_to(state, pages.fitted(pages.playing));
    state.page_due = due;
    prepare(state, prepared);
}

/// Plays page `page`, from where the turns go on.
pub(super) fn turn_to(state: &mut SequencerState, page: (usize, usize)) {
    state.page_due = page;
    if (state.page_x, state.page_y) != page {
        see(state, |state| (state.page_x, state.page_y) = page);
        show_page(state);
    }
}

/// Runs `turn`; where it changes the page seen, a held lit tile stays on at its release.
fn see(state: &mut SequencerState, turn: impl FnOnce(&mut SequencerState)) {
    let seen = state.page_seen();
    turn(state);
    if state.page_seen() != seen {
        state.pending_offs.clear();
    }
}

/// Reads the tiles of the page that plays.
pub(super) fn show_page(state: &mut SequencerState) {
    (state.tiles, state.levels) = page_tiles(state, (state.page_x, state.page_y));
}

/// The tiles of page `x`, `y` and their levels, all dark on one never drawn.
pub(super) fn page_tiles(state: &SequencerState, (x, y): (usize, usize)) -> (Vec<bool>, Vec<u8>) {
    let page = stored_page(state.pages.as_deref().unwrap_or_default(), x, y);
    let mut tiles = page.map(|page| page.tiles.clone()).unwrap_or_default();
    tiles.resize(TILE_COUNT, false);
    let levels = fitted(&tiles, page.map_or(&[][..], |page| &page.levels));
    (tiles, levels)
}

/// Whether the coming step turns the page, more than one or not.
pub(super) fn turn_is_due(state: &SequencerState) -> bool {
    state.advance_steps > 0
        && state.tick_counter > 0
        && state.tick_counter.is_multiple_of(state.advance_steps)
}

/// How many turns come before step `step`, one due on it not counted.
pub(super) fn turns_before(state: &SequencerState, step: usize) -> usize {
    step.saturating_sub(1) / state.advance_steps.max(1)
}
