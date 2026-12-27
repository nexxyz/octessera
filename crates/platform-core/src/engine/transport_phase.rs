//! Where a layer stands in the transport: its step count, the tiles under the scan bar, and the
//! restarts and resets that start its phase over.

use super::{to_snapshot, NativeLayerEngine};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::GridSnapshot;
use crate::interpretation_scan::{scan_line, scan_pass};

/// The longest scan bar: a whole column or row.
pub(super) const SCAN_BAR_LEN: usize = if GRID_WIDTH > GRID_HEIGHT {
    GRID_WIDTH
} else {
    GRID_HEIGHT
};

/// The steps a layer's scan line and its world stood still for and would have played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct MissedSteps {
    line: usize,
    world: usize,
}

/// Where a layer stands: its scan line's step, and the steps it missed.
#[derive(Clone, Copy, Debug)]
pub struct LayerPlace(usize, MissedSteps);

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
    /// `after`, in another direction; what the behavior counts of its steps follows the line.
    pub fn turn_scan_line_round(
        &mut self,
        before: &crate::TickStrategy,
        after: &crate::TickStrategy,
    ) {
        self.join_song(crate::interpretation_scan::turned_round_tick(
            GRID_WIDTH,
            GRID_HEIGHT,
            self.tick + self.missed.line,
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
        self.missed = MissedSteps::default();
        self.tile_notes.forget_strikes();
    }

    /// Forgets the presses kept for the next step, as Stop does; see `BehaviorWorld`.
    pub fn forget_presses_ahead(&mut self) {
        self.state.forget_presses_ahead();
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

    pub fn set_interpretation_tick(&mut self, tick: usize) {
        self.tick = tick;
    }

    /// Where the scan line is, with the steps it and the world missed.
    pub fn place(&self) -> LayerPlace {
        LayerPlace(self.tick, self.missed)
    }

    /// Goes on at `place`, where the engine this one replaces stood.
    pub fn take_place(&mut self, LayerPlace(tick, missed): LayerPlace) {
        self.tick = tick;
        self.missed = missed;
    }

    /// Puts the layer at step `tick` while the transport runs: its scan line and what its behavior
    /// counts of its steps. A world that missed steps joins the line once it catches up.
    pub fn join_song(&mut self, tick: usize) {
        self.tick = tick;
        self.missed.line = 0;
        if self.missed.world == 0 {
            self.state.join_song(tick);
        }
    }

    /// Whether the layer plays step `step` next, as one that ran since Play would: its scan line
    /// and what its behavior counts, each within its own cycle, with the steps it missed.
    pub fn stands_at(&self, step: usize) -> bool {
        let same = |at: usize, cycle: usize| at % cycle.max(1) == step % cycle.max(1);
        let pass = scan_pass(
            GRID_WIDTH,
            GRID_HEIGHT,
            &self.interpretation_profile.state.tick,
        );
        (!self.interpretation_profile.scans() || same(self.tick + self.missed.line, pass))
            && self
                .state
                .step_in_cycle()
                .is_none_or(|(at, cycle)| same(at + self.missed.world, cycle))
    }

    /// Puts the layer's scan line and what its behavior counts at step `step`, as if it had run
    /// since Play.
    pub fn stand_at(&mut self, step: usize) {
        self.tick = step;
        self.missed = MissedSteps::default();
        self.state.stand_at(step);
    }

    /// Counts a step the scan `line`, the `world` or both stood still for.
    pub fn miss_step(&mut self, line: bool, world: bool) {
        self.missed.line += usize::from(line);
        self.missed.world += usize::from(world);
    }

    /// Goes on where the scan line, and with `world` what the behavior counts, would be had they
    /// stood still for no step. The next step plays the tiles that changes, as it plays a press.
    pub fn catch_up(&mut self, world: bool) {
        self.tick += std::mem::take(&mut self.missed.line);
        if world && self.missed.world > 0 {
            let shown = self.behavior.render_model(&self.state).ok();
            self.state
                .pass_steps(std::mem::take(&mut self.missed.world));
            self.state.join_song(self.tick);
            if !self.interpretation_profile.scans() && self.unplayed_before.is_none() {
                self.unplayed_before = shown.map(|shown| to_snapshot(&shown));
            }
        }
    }

    /// Counts one step without ticking the behavior.
    pub fn advance_interpretation_tick(&mut self) {
        self.tick = self.tick.saturating_add(1);
    }
}
