//! Where a layer stands in the transport: its step count, the tiles under the scan bar, and the
//! restarts and resets that start its phase over.

use super::{to_snapshot, NativeLayerEngine};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::GridSnapshot;
use crate::interpretation_scan::scan_line;

/// The longest scan bar: a whole column or row.
pub(super) const SCAN_BAR_LEN: usize = if GRID_WIDTH > GRID_HEIGHT {
    GRID_WIDTH
} else {
    GRID_HEIGHT
};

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
            self.tick,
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
        self.page_before_resync = None;
        self.tile_notes.forget_strikes();
    }

    /// Forgets the presses kept for the next step, as Stop does; see `BehaviorWorld`.
    pub fn forget_presses_ahead(&mut self) {
        self.state.forget_presses_ahead();
    }

    /// Starts the step count and the behavior's own phase over, as a Rate resync does, but keeps
    /// what the scan bar saw, the strikes and the waiting presses, so the notes still sounding get
    /// their Offs, and the page it jumped from, so the next step turns the page. On a layer that
    /// does not scan the next step plays what the restart changed, as it plays a press; a grid
    /// that does not render keeps nothing, and the next step reports that render error.
    pub fn restart_transport_phase(&mut self) {
        self.page_before_resync
            .get_or_insert(self.state.page_in_view());
        if !self.interpretation_profile.scans() && self.unplayed_before.is_none() {
            if let Ok(model) = self.model() {
                self.unplayed_before = Some(to_snapshot(&model));
            }
        }
        self.restart_phase();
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

    /// Puts the layer at step `tick` while the transport runs: its scan line and what its behavior
    /// counts of its steps.
    pub fn join_song(&mut self, tick: usize) {
        self.tick = tick;
        self.state.join_song(tick);
    }

    /// Counts one step without ticking the behavior.
    pub fn advance_interpretation_tick(&mut self) {
        self.tick = self.tick.saturating_add(1);
    }
}
