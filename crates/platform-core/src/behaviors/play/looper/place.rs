//! Where the loop stands: started over at its first step, or put at another step of it.

use super::recording::end_presses_played;
use super::{down_tiles, LooperEventKind, LooperState};
use crate::behavior::StepPhase;
use crate::behaviors::native_impl::grid_transitions::{trigger_types_from_tiles, TILE_COUNT};

/// The loop starts over at its first step with only the held keys lit.
pub(super) fn start_over(state: &mut LooperState) {
    stand_at(state, 0);
    state.playback_tiles.fill(false);
    let tiles = down_tiles(state);
    state.trigger_types = trigger_types_from_tiles(&state.tiles, &tiles);
    state.tiles = tiles;
}

/// The loop goes on with step `step`, counted round its length. The next step ends the tiles it
/// left playing. A press recorded on the coming step ahead of time sounded for it, so it moves to
/// `step` with it, and so does its release; the release of an earlier press stays with that press.
pub(super) fn stand_at(state: &mut LooperState, step: usize) {
    let length = state.length_steps.max(1);
    let step = step % length;
    if step == state.step_index {
        return;
    }
    end_presses_played(state, StepPhase::Stopped);
    let ahead = length - state.step_index + step;
    let mut moved = [false; TILE_COUNT];
    for (marked, event) in std::mem::take(&mut state.skip_once) {
        let press = event.kind == LooperEventKind::Press;
        moved[event.tile] |= press;
        let from = usize::from(marked);
        let at = state.steps[from].iter().rposition(|one| *one == event);
        let (true, Some(at)) = (moved[event.tile], at) else {
            continue;
        };
        let to = (from + ahead) % length;
        state.steps[from].remove(at);
        state.steps[to].push(event);
        state.skip_once.push((to as u8, event));
        if press {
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
