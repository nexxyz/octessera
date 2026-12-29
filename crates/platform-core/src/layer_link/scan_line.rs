//! Where a layer's scan line stands: its step count, the tiles it read last, and what starts it over
//! or puts it elsewhere.

use super::LayerLink;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::GridSnapshot;
use crate::interpretation_scan::{scan_line, scan_pass, turned_round_tick};
use crate::TickStrategy;

/// The longest scan line: a whole column or row.
pub(super) const SCAN_LINE_LEN: usize = if GRID_WIDTH > GRID_HEIGHT {
    GRID_WIDTH
} else {
    GRID_HEIGHT
};

impl LayerLink {
    /// Stores the tiles under the line at this step, position by position, for the next step to
    /// compare with, whichever section or way the line moves next.
    pub(super) fn remember_scan_line(&mut self, next: &GridSnapshot) {
        let strategy = &self.interpretation_profile.state.tick;
        let line = scan_line(next.width, next.height, self.tick, strategy);
        for (seen, tile) in self.scan_line.iter_mut().zip(line) {
            *seen = next.tiles.get(tile).copied().unwrap_or(false);
        }
    }

    pub(crate) fn playing_scan_line(&self) -> Vec<usize> {
        if !self.interpretation_profile.scans() {
            return Vec::new();
        }
        scan_line(
            GRID_WIDTH,
            GRID_HEIGHT,
            self.tick.saturating_sub(usize::from(!self.reads_again)),
            &self.interpretation_profile.state.tick,
        )
    }

    pub(crate) fn turn_scan_line_round(&mut self, before: &TickStrategy, after: &TickStrategy) {
        (self.tick, self.reads_again) = turned_round_tick(
            GRID_WIDTH,
            GRID_HEIGHT,
            (self.tick, self.reads_again),
            before,
            after,
        );
    }

    pub(crate) fn forget_drained_notes(&mut self) {
        self.scan_line = [false; SCAN_LINE_LEN];
        self.tile_notes.forget_notes();
    }

    pub(crate) fn start_over(&mut self) {
        self.start_line_at(0);
        self.scan_line = [false; SCAN_LINE_LEN];
        self.unplayed_before = None;
        self.tile_notes.forget_strikes();
    }

    pub(crate) fn tick(&self) -> usize {
        self.tick
    }

    pub(crate) fn start_line_at(&mut self, tick: usize) {
        self.reads_again &= self.tick == tick;
        self.tick = tick;
    }

    /// Goes on where `replaced` stood. A scan line also keeps what it read last and the notes it
    /// has sounding.
    pub(crate) fn take_place(&mut self, replaced: Self) {
        self.tick = replaced.tick;
        self.reads_again = replaced.reads_again;
        if self.interpretation_profile.scans() {
            self.scan_line = replaced.scan_line;
            self.tile_notes = replaced.tile_notes;
            self.page_played = replaced.page_played;
        }
    }

    pub(crate) fn line_stands_at(&self, step: usize) -> bool {
        let strategy = &self.interpretation_profile.state.tick;
        same_step(
            self.tick,
            step,
            scan_pass(GRID_WIDTH, GRID_HEIGHT, strategy),
        )
    }
}

pub(crate) fn same_step(at: usize, step: usize, cycle: usize) -> bool {
    at % cycle.max(1) == step % cycle.max(1)
}
