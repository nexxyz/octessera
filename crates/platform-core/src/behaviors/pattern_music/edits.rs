use super::lanes::{lane_position, tile_active};
use super::PatternBehaviorState;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};

/// A press's mark at a lane position (`lanes::lane_position`) of one row: the tile there is lit
/// (`on`) or dark whatever the pattern draws, wherever the pattern brings that position round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternEdit {
    pub row: u8,
    pub step: u8,
    pub on: bool,
}

/// Flips the pressed tile and keeps the flip as an edit at its lane position, dropping the edit
/// instead when the flip puts the tile back to what the pattern draws there.
pub(super) fn toggle_edit(state: &mut PatternBehaviorState, x: usize, y: usize) {
    // The grid shows the step that played last, one behind `phase`.
    let next = state.phase;
    state.phase = next.saturating_sub(1);
    let step = lane_position(state, x, y);
    let on = !state.tiles[grid_index(x, y)];
    state
        .edits
        .retain(|edit| (edit.row as usize, edit.step) != (y, step));
    if on != tile_active(state, x, y) {
        state.edits.push(PatternEdit {
            row: y as u8,
            step,
            on,
        });
    }
    for column in 0..GRID_WIDTH {
        if lane_position(state, column, y) == step {
            state.tiles[grid_index(column, y)] =
                edit_at(state, column, y).unwrap_or_else(|| tile_active(state, column, y));
        }
    }
    state.phase = next;
}

/// The edit's value for tile (x, y), if one is kept at its lane position.
pub(super) fn edit_at(state: &PatternBehaviorState, x: usize, y: usize) -> Option<bool> {
    if state.edits.is_empty() {
        return None;
    }
    let step = lane_position(state, x, y);
    state
        .edits
        .iter()
        .find(|edit| (edit.row as usize, edit.step) == (y, step))
        .map(|edit| edit.on)
}

/// One edit per lane position, in the grid's rows.
pub(super) fn normalize(edits: &mut Vec<PatternEdit>) {
    let mut seen = Vec::with_capacity(edits.len());
    edits.retain(|edit| {
        let key = (edit.row, edit.step);
        let keep = (edit.row as usize) < GRID_HEIGHT && !seen.contains(&key);
        seen.push(key);
        keep
    });
}
