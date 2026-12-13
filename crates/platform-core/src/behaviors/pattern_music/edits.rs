use super::lanes::{canon_delay, tile_active, POLYRHYTHM_LENGTHS};
use super::PatternBehaviorState;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};

/// The longest lane repeat, so every step fits a `u32` row mask.
const MAX_STEPS: usize = 32;

/// A press's mark at a lane position (`EditPositions`): the tile there is lit (`on`) or dark
/// whatever the pattern draws, wherever the pattern brings that position round. `row` is the
/// grid row, counted from the melody's climb in motif and phrase.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternEdit {
    pub row: u8,
    pub step: u8,
    pub on: bool,
}

/// Where each tile sits in its lane on the current page: the lane step its column plays, counted
/// within the lane's repeat. Polyrhythm, euclid and canon count their running steps; the others
/// scroll, a page turn moving each column's step one column left (two for chords' pairs).
pub(super) struct EditPositions {
    origin: usize,
    lengths: [usize; GRID_HEIGHT],
    leader_shift: usize,
    climb: usize,
}

impl EditPositions {
    pub(super) fn new(state: &PatternBehaviorState) -> Self {
        let page = (state.phase / state.cycle_length as u64) as usize;
        let scrolling = |length: usize| (page, [length; GRID_HEIGHT]);
        let (origin, lengths) = match state.kind.as_str() {
            "polyrhythm" => (page * GRID_WIDTH, POLYRHYTHM_LENGTHS),
            "euclid" => (page * GRID_WIDTH, std::array::from_fn(|y| 8 + y)),
            "canon" => (page * GRID_WIDTH, [MAX_STEPS; GRID_HEIGHT]),
            "chords" => (page * 2, [16; GRID_HEIGHT]),
            "motif" => scrolling(8),
            "contour" => scrolling(14),
            "cadence" => scrolling(16),
            "phrase" => scrolling(24),
            "fills" => scrolling(32),
            _ => scrolling((state.cycle_length as usize).max(8)),
        };
        let leader_shift = match state.kind.as_str() {
            "canon" => canon_delay(state),
            _ => 0,
        };
        let climb = match state.kind.as_str() {
            "motif" | "phrase" => page % 3,
            _ => 0,
        };
        Self {
            origin,
            lengths,
            leader_shift,
            climb,
        }
    }

    /// The edit row and lane step of tile (x, y).
    pub(super) fn of(&self, x: usize, y: usize) -> (usize, usize) {
        let shift = if y < GRID_HEIGHT / 2 {
            self.leader_shift
        } else {
            0
        };
        let row = (y + GRID_HEIGHT - self.climb) % GRID_HEIGHT;
        (row, (self.origin + x + shift) % self.lengths[y])
    }
}

/// The edits as per-row step masks, so a redraw looks each tile up at once.
pub(super) struct EditMasks {
    set: [u32; GRID_HEIGHT],
    on: [u32; GRID_HEIGHT],
}

impl EditMasks {
    pub(super) fn new(edits: &[PatternEdit]) -> Self {
        let mut masks = Self {
            set: [0; GRID_HEIGHT],
            on: [0; GRID_HEIGHT],
        };
        for edit in edits {
            let bit = 1 << edit.step;
            masks.set[edit.row as usize] |= bit;
            if edit.on {
                masks.on[edit.row as usize] |= bit;
            }
        }
        masks
    }

    pub(super) fn at(&self, (row, step): (usize, usize)) -> Option<bool> {
        let bit = 1 << step;
        (self.set[row] & bit != 0).then_some(self.on[row] & bit != 0)
    }
}

/// Flips the pressed tile and keeps the flip as an edit at its lane position, dropping the edit
/// instead when the flip puts the tile back to what the pattern draws there.
pub(super) fn toggle_edit(state: &mut PatternBehaviorState, x: usize, y: usize) {
    // The grid shows the step that played last, one behind `phase`.
    let next = state.phase;
    state.phase = next.saturating_sub(1);
    let positions = EditPositions::new(state);
    let (row, step) = positions.of(x, y);
    let on = !state.tiles[grid_index(x, y)];
    state
        .edits
        .retain(|edit| (edit.row as usize, edit.step as usize) != (row, step));
    if on != tile_active(state, x, y) {
        state.edits.push(PatternEdit {
            row: row as u8,
            step: step as u8,
            on,
        });
    }
    let masks = EditMasks::new(&state.edits);
    for column in 0..GRID_WIDTH {
        if positions.of(column, y) == (row, step) {
            state.tiles[grid_index(column, y)] = masks
                .at((row, step))
                .unwrap_or_else(|| tile_active(state, column, y));
        }
    }
    state.phase = next;
}

/// One edit per lane position, in the grid's rows and the longest lane.
pub(super) fn normalize(edits: &mut Vec<PatternEdit>) {
    let mut seen = Vec::with_capacity(edits.len());
    edits.retain(|edit| {
        let key = (edit.row, edit.step);
        let keep = (edit.row as usize) < GRID_HEIGHT
            && (edit.step as usize) < MAX_STEPS
            && !seen.contains(&key);
        seen.push(key);
        keep
    });
}
