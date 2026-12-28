//! Where the loop stands: started over at its first step, or put at another step of it.

use super::recording::end_presses_played;
use super::{down_tiles, LooperEventKind, LooperState};
use crate::behaviors::native_impl::grid_transitions::trigger_types_from_tiles;

/// The loop starts over at its first step with only the held keys lit. Of the presses that sounded
/// live ahead of their step, only those on it are still to be skipped there.
pub(super) fn start_over(state: &mut LooperState) {
    let previous = state.tiles.clone();
    if state.step_index != 0 {
        end_presses_played(state);
    }
    state.step_index = 0;
    state.skip_once.retain(|&(marked, _)| marked == 0);
    state.playback_tiles.fill(false);
    state.tiles = down_tiles(state);
    state.trigger_types = trigger_types_from_tiles(&previous, &state.tiles);
}

/// The loop goes on with step `step`, counted round its length. The next step ends the tiles it
/// left playing. What was recorded on the coming step ahead of time sounded for it, so it moves
/// to `step` with it.
pub(super) fn stand_at(state: &mut LooperState, step: usize) {
    let length = state.length_steps.max(1);
    let step = step % length;
    if step == state.step_index {
        return;
    }
    end_presses_played(state);
    let ahead = length - state.step_index + step;
    for (marked, event) in &mut state.skip_once {
        let from = usize::from(*marked);
        let to = (from + ahead) % length;
        let Some(at) = state.steps[from].iter().rposition(|one| one == event) else {
            continue;
        };
        state.steps[from].remove(at);
        state.steps[to].push(*event);
        *marked = to as u8;
        if event.kind == LooperEventKind::Press {
            state.recorded_press_steps[event.tile] = to as u8;
        }
    }
    state.step_index = step;
    state.released_after_press.fill(true);
}

/// The loop passes a step without playing it. The step to come ends the tiles it left playing.
pub(super) fn pass_step(state: &mut LooperState) {
    let passed = state.step_index;
    state.step_index = (passed + 1) % state.length_steps.max(1);
    state
        .skip_once
        .retain(|&(marked, _)| usize::from(marked) != passed);
    state.released_after_press.fill(true);
}
