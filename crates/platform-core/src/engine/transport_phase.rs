//! Where a layer stands in the transport: its step count, the tiles under the scan bar, and the
//! restarts and resets that start its phase over.

use super::NativeLayerEngine;
use crate::behaviors::NativeBehaviorState;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::GridSnapshot;
use crate::interpretation_scan::{scan_line, scan_pass};

/// The longest scan bar: a whole column or row.
pub(super) const SCAN_BAR_LEN: usize = if GRID_WIDTH > GRID_HEIGHT {
    GRID_WIDTH
} else {
    GRID_HEIGHT
};

/// Where a layer stands: its scan line's step, the steps the line missed, and what its behavior
/// counts.
#[derive(Clone, Copy, Debug)]
pub struct LayerPlace(usize, usize, Option<usize>);

impl NativeLayerEngine {
    /// Stores the tiles under the bar at this step, position by position, for the next step to
    /// compare with, whichever section or way the bar moves next.
    pub(super) fn remember_scan_bar(&mut self, next: &GridSnapshot) {
        let strategy = &self.interpretation_profile.state.tick;
        let line = scan_line(next.width, next.height, self.tick, strategy);
        for (seen, tile) in self.scan_bar.iter_mut().zip(line) {
            *seen = next.tiles.get(tile).copied().unwrap_or(false);
        }
    }

    /// The tiles under the scan bar at the step that sounded last, before the first step those it
    /// plays first; none when the layer does not scan.
    pub fn shown_scan_line(&self) -> impl Iterator<Item = usize> {
        let tiles = if self.interpretation_profile.scans() {
            scan_line(
                GRID_WIDTH,
                GRID_HEIGHT,
                self.tick.saturating_sub(1),
                &self.interpretation_profile.state.tick,
            )
        } else {
            Vec::new()
        };
        tiles.into_iter()
    }

    /// Keeps the scan line where `before`, the scan it ran until now, left it when it goes on as
    /// `after`, in another direction.
    pub fn turn_scan_line_round(
        &mut self,
        before: &crate::TickStrategy,
        after: &crate::TickStrategy,
    ) {
        self.start_line_at(crate::interpretation_scan::turned_round_tick(
            GRID_WIDTH,
            GRID_HEIGHT,
            self.tick + self.missed_by_line,
            before,
            after,
        ));
    }

    /// Whether inputs changed tiles that wait for the next step to play them.
    pub fn has_unplayed_presses(&self) -> bool {
        self.unplayed_before.is_some()
    }

    /// Forgets what the scan bar saw, so its next step compares with dark tiles, and the notes
    /// the layer's steps had sounding, which the drain that calls this ended.
    pub fn forget_drained_notes(&mut self) {
        self.scan_bar = [false; SCAN_BAR_LEN];
        self.tile_notes.forget_notes();
    }

    pub fn reset_transport_phase(&mut self) {
        self.restart_phase();
        self.scan_bar = [false; SCAN_BAR_LEN];
        self.unplayed_before = None;
        self.missed_by_line = 0;
        self.tile_notes.forget_strikes();
    }

    /// Forgets the presses kept for the next step, as Stop does; see `BehaviorWorld`.
    pub fn forget_presses_ahead(&mut self) {
        self.state.forget_presses_ahead();
    }

    /// Remembers the presses the engine whose state was `before` already played live ahead of the
    /// step to come; see `BehaviorWorld`.
    pub fn keep_presses_ahead(&mut self, before: &NativeBehaviorState) {
        self.state.keep_presses_ahead(before);
    }

    fn restart_phase(&mut self) {
        self.tick = 0;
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
        self.tick = tick;
        self.missed_by_line = 0;
    }

    pub fn place(&self) -> LayerPlace {
        let counted = self.state.step_in_cycle().map(|(at, _)| at);
        LayerPlace(self.tick, self.missed_by_line, counted)
    }

    /// Goes on at `place`, where the engine this one replaces stood.
    pub fn take_place(&mut self, LayerPlace(tick, missed, counted): LayerPlace) {
        self.tick = tick;
        self.missed_by_line = missed;
        if let Some(step) = counted {
            self.state.stand_at(step);
        }
    }

    /// Whether the layer plays step `step` next, as one that ran since Play would: its scan line
    /// and what its behavior counts, each within its own cycle.
    pub fn stands_at(&self, step: usize) -> bool {
        let same = |at: usize, cycle: usize| at % cycle.max(1) == step % cycle.max(1);
        let pass = scan_pass(
            GRID_WIDTH,
            GRID_HEIGHT,
            &self.interpretation_profile.state.tick,
        );
        (!self.interpretation_profile.scans() || same(self.tick + self.missed_by_line, pass))
            && self
                .state
                .step_in_cycle()
                .is_none_or(|(at, cycle)| same(at, cycle))
    }

    /// Puts the layer's scan line and what its behavior counts at step `step`, as if it had run up
    /// to there.
    pub fn stand_at(&mut self, step: usize) {
        self.start_line_at(step);
        self.state.stand_at(step);
    }

    /// Starts the layer's scan line and what its behavior counts over with the step to come, from
    /// the tiles and the page in view.
    pub fn start_count_over(&mut self) {
        self.start_line_at(0);
        self.state.start_count_over();
    }

    /// Whether the behavior counts its layer's steps.
    pub fn counts_steps(&self) -> bool {
        self.state.step_in_cycle().is_some()
    }

    /// Counts a step for which the world stands still.
    pub fn pass_world_step(&mut self) {
        self.state.pass_step();
    }

    /// Counts a step for which the whole layer stands still, the line where it shows.
    pub fn pass_step(&mut self) {
        self.missed_by_line += 1;
        self.state.pass_step();
    }

    /// The scan line goes on where it would be had it stood still for no step.
    pub fn catch_up(&mut self) {
        self.tick += std::mem::take(&mut self.missed_by_line);
    }

    /// Counts one step without ticking the behavior.
    pub fn advance_interpretation_tick(&mut self) {
        self.tick = self.tick.saturating_add(1);
    }
}
