//! Recording into the loop: where a press or release lands, the skip marks of events that
//! already sounded live, and punching in and out.

use super::{
    combined_tiles, down_tiles, LooperEvent, LooperEventKind, LooperMode, LooperState, SkipOnce,
    MAX_EVENTS_PER_STEP,
};
use crate::behavior::StepPhase;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;

/// Records a press or release of `tile` played somewhere else, such as on a MIDI keyboard,
/// while overdubbing, at the same step a grid press would land on. The note already sounded,
/// so the tile is not struck, but it is down, as a held pad is, from the key's press to its
/// release; with several keys down on the tile, its release is the last key-up. False when it
/// records nothing.
pub(crate) fn record_outside_tile(
    state: &mut LooperState,
    tile: usize,
    pressed: bool,
    phase: StepPhase,
) -> bool {
    if tile >= TILE_COUNT {
        return false;
    }
    let recording = state.mode == LooperMode::Overdub;
    let down = &mut state.keyboard_down[tile];
    if !pressed {
        *down = down.saturating_sub(1);
    } else if recording {
        *down = down.saturating_add(1);
    }
    let still_down = *down > 0;
    state.tiles = combined_tiles(&down_tiles(state), &state.playback_tiles);
    if !recording || !pressed && still_down {
        return false;
    }
    let kind = if pressed {
        LooperEventKind::Press
    } else {
        LooperEventKind::Release
    };
    record_event(state, LooperEvent { tile, kind }, phase);
    true
}

/// Puts an event played now on the nearest step. While the transport runs that is the step
/// sounding now in its first half, and the next step in its second half, which then skips the
/// event once on this pass because it already sounded live. While stopped it is the step the
/// playhead waits on. A release that would share a step with its press goes one step later, so
/// a short note still sounds. A release whose press was not recorded, as of a key down since
/// before punching in, is not kept.
pub(super) fn record_event(state: &mut LooperState, event: LooperEvent, phase: StepPhase) {
    let bit = 1_u64 << event.tile;
    if event.kind == LooperEventKind::Release && state.recorded_presses & bit == 0 {
        return;
    }
    let length = state.length_steps.clamp(1, state.steps.len().max(1));
    let next = state.step_index % length;
    let sounding = (next + length - 1) % length;
    let mut step = match phase {
        StepPhase::FirstHalf => sounding,
        StepPhase::SecondHalf => (sounding + 1) % length,
        StepPhase::Stopped => next,
    };
    let mut ahead = phase == StepPhase::SecondHalf;
    let pressed_here = |events: &Vec<LooperEvent>| {
        events
            .iter()
            .rev()
            .find(|recorded| recorded.tile == event.tile)
            .is_some_and(|recorded| recorded.kind == LooperEventKind::Press)
    };
    if event.kind == LooperEventKind::Release && state.steps.get(step).is_some_and(pressed_here) {
        step = (step + 1) % length;
        ahead = phase != StepPhase::Stopped;
    }
    let Some(events) = state.steps.get_mut(step) else {
        return;
    };
    if events.len() >= MAX_EVENTS_PER_STEP {
        return;
    }
    events.push(event);
    if event.kind == LooperEventKind::Press {
        state.recorded_presses |= bit;
        state.recorded_press_steps[event.tile] = u8::try_from(step).unwrap_or(u8::MAX);
    } else {
        state.recorded_presses &= !bit;
    }
    if ahead {
        if let Some(slot) = state.skip_once.iter_mut().find(|slot| slot.is_none()) {
            *slot = skip_mark(step, &event);
        }
    }
}

fn skip_mark(step: usize, event: &LooperEvent) -> SkipOnce {
    Some((
        u8::try_from(step).ok()?,
        u8::try_from(event.tile).ok()?,
        event.kind,
    ))
}

/// True, and forgets the mark, when `event` on `step` already sounded live on this pass.
pub(super) fn take_skip_once(skip_once: &mut [SkipOnce], step: usize, event: &LooperEvent) -> bool {
    let Some(slot) = skip_once
        .iter_mut()
        .find(|slot| slot.is_some() && **slot == skip_mark(step, event))
    else {
        return false;
    };
    *slot = None;
    true
}

/// Switches to `mode`; punching out with pads or keyboard keys still down records their
/// releases now, so no recorded press plays on pass after pass without an end, and forgets every
/// recorded press, so a key let up after punching back in records no lone release. The keys stay
/// down until they are let up.
pub(super) fn punch(mut state: LooperState, mode: LooperMode, phase: StepPhase) -> LooperState {
    if state.mode == LooperMode::Overdub && mode == LooperMode::Play {
        for (tile, down) in down_tiles(&state).into_iter().enumerate() {
            if !down {
                continue;
            }
            let release = LooperEvent {
                tile,
                kind: LooperEventKind::Release,
            };
            record_event(&mut state, release, phase);
        }
        state.recorded_presses = 0;
    }
    LooperState { mode, ..state }
}
