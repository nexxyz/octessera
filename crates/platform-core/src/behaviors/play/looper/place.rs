//! Where the loop stands: started over at its first step, or put at another step of it.

use super::{down_tiles, LooperState};
use crate::behaviors::native_impl::grid_transitions::trigger_types_from_tiles;

/// The loop starts over at its first step with only the held keys lit.
pub(super) fn start_over(state: &mut LooperState) {
    let previous = state.tiles.clone();
    jump(state, 0);
    state.tiles = down_tiles(state);
    state.trigger_types = trigger_types_from_tiles(&previous, &state.tiles);
}

/// The loop goes on with step `step`, counted round its length. The next step ends the tiles it
/// left playing.
pub(super) fn stand_at(state: &mut LooperState, step: usize) {
    let step = step % state.length_steps.max(1);
    if step != state.step_index {
        jump(state, step);
    }
}

/// Moves the playhead to `step`. Of the presses that sounded live ahead of their step, only those
/// on `step` are still to be skipped there.
fn jump(state: &mut LooperState, step: usize) {
    state.step_index = step;
    state
        .skip_once
        .retain(|&(marked, _)| usize::from(marked) == step);
    state.playback_tiles.fill(false);
}
