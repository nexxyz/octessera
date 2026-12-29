//! Where a layer stands in the transport: its step count, the tiles under the scan line, and the
//! restarts and resets that start its phase over.

use super::NativeLayerEngine;
use crate::behavior::StepPhase;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::GridSnapshot;
use crate::interpretation_scan::{scan_line, scan_pass};

/// The longest scan line: a whole column or row.
pub(super) const SCAN_LINE_LEN: usize = if GRID_WIDTH > GRID_HEIGHT {
    GRID_WIDTH
} else {
    GRID_HEIGHT
};

impl NativeLayerEngine {
    /// Stores the tiles under the line at this step, position by position, for the next step to
    /// compare with, whichever section or way the line moves next.
    pub(super) fn remember_scan_line(&mut self, next: &GridSnapshot) {
        let strategy = &self.interpretation_profile.state.tick;
        let line = scan_line(next.width, next.height, self.tick, strategy);
        for (seen, tile) in self.scan_line.iter_mut().zip(line) {
            *seen = next.tiles.get(tile).copied().unwrap_or(false);
        }
    }

    /// The tiles under the scan line as the grid shows them: none while it shows a page that does not
    /// play.
    pub fn shown_scan_line(&self) -> impl Iterator<Item = usize> {
        let shown = self.plays_the_page_seen();
        self.playing_scan_line().filter(move |_| shown)
    }

    /// The tiles under the scan line at the step that sounded last, before the first step those it
    /// plays first; none when the layer does not scan.
    pub fn playing_scan_line(&self) -> impl Iterator<Item = usize> {
        let tiles = if self.interpretation_profile.scans() {
            scan_line(
                GRID_WIDTH,
                GRID_HEIGHT,
                self.tick.saturating_sub(usize::from(!self.reads_again)),
                &self.interpretation_profile.state.tick,
            )
        } else {
            Vec::new()
        };
        tiles.into_iter()
    }

    /// The scan line, which ran as `before` until now, goes on as `after`, in another direction, from
    /// where it is: where that turns it round it reads the line it is on again, as at a ping-pong's
    /// ends.
    pub fn turn_scan_line_round(
        &mut self,
        before: &crate::TickStrategy,
        after: &crate::TickStrategy,
    ) {
        let (tick, reads_again) = crate::interpretation_scan::turned_round_tick(
            GRID_WIDTH,
            GRID_HEIGHT,
            (self.tick, self.reads_again),
            before,
            after,
        );
        self.tick = tick;
        self.reads_again = reads_again;
    }

    /// Whether inputs changed tiles that wait for the next step to play them.
    pub fn has_unplayed_presses(&self) -> bool {
        self.unplayed_before.is_some()
    }

    /// Forgets what the scan line saw, so its next step compares with dark tiles, and the notes
    /// the layer's steps had sounding, which the drain that calls this ended.
    pub fn forget_drained_notes(&mut self) {
        self.scan_line = [false; SCAN_LINE_LEN];
        self.tile_notes.forget_notes();
    }

    pub fn reset_transport_phase(&mut self) {
        self.start_line_at(0);
        self.start_world_over();
        self.scan_line = [false; SCAN_LINE_LEN];
        self.unplayed_before = None;
        self.tile_notes.forget_strikes();
    }

    /// Forgets the presses kept for the next step, as Stop does; see `BehaviorWorld`.
    pub fn forget_presses_ahead(&mut self) {
        self.state.forget_presses_ahead();
    }

    /// Has the next step strike the presses still down again; see `BehaviorWorld`.
    pub fn strike_held_presses_again(&mut self) {
        self.state.strike_held_presses_again();
    }

    /// Ends the recording of the presses still down; see `BehaviorWorld`.
    pub fn end_recorded_presses(&mut self, phase: StepPhase) {
        self.state.end_recorded_presses(phase);
    }

    /// Puts the behavior at its first step, under a scan line that goes on.
    pub fn start_world_over(&mut self) {
        let state = &mut self.state;
        self.random.scope(|| state.reset_transport_phase());
    }

    pub fn restart_random(&mut self) {
        self.random.restart();
    }

    pub fn interpretation_tick(&self) -> usize {
        self.tick
    }

    /// Lets the scan line play its step `tick` next.
    pub fn start_line_at(&mut self, tick: usize) {
        self.reads_again &= self.tick == tick;
        self.tick = tick;
    }

    /// Goes on where `replaced`, the engine this one starts over from, stood, with what the player
    /// drew or recorded on it and the presses still down. A scan line also keeps what it read last
    /// and the notes it has sounding.
    pub fn take_place(&mut self, replaced: Self) {
        self.tick = replaced.tick;
        self.reads_again = replaced.reads_again;
        if let Some((step, _)) = replaced.state.step_in_cycle() {
            self.state.stand_at(step);
        }
        self.state.keep_handmade(replaced.state);
        if self.interpretation_profile.scans() {
            self.scan_line = replaced.scan_line;
            self.tile_notes = replaced.tile_notes;
            self.page_played = replaced.page_played;
        }
    }

    /// Whether the behavior plays its step `step` next, within the cycle it counts.
    pub fn world_stands_at(&self, step: usize) -> bool {
        let counted = self.state.step_in_cycle();
        counted.is_none_or(|(at, cycle)| same_step(at, step, cycle))
    }

    /// Whether the scan line plays its step `step` next, within its pass.
    pub fn line_stands_at(&self, step: usize) -> bool {
        let strategy = &self.interpretation_profile.state.tick;
        same_step(
            self.tick,
            step,
            scan_pass(GRID_WIDTH, GRID_HEIGHT, strategy),
        )
    }

    /// Puts what the behavior counts at its step `step`, as if it had run up to there. The tiles stay
    /// until the step to come.
    pub fn start_world_at(&mut self, step: usize) {
        self.state.stand_at(step);
    }
}

fn same_step(at: usize, step: usize, cycle: usize) -> bool {
    at % cycle.max(1) == step % cycle.max(1)
}
