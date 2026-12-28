//! Recording into the loop: where a press or release lands, the skip marks of events that
//! already sounded live, and punching in and out.

use super::{
    combined_tiles, down_tiles, LooperEvent, LooperEventKind, LooperMode, LooperState, SkipOnce,
    MAX_EVENTS_PER_STEP, SKIP_ONCE_SLOTS,
};
use crate::behavior::StepPhase;
use crate::behavior::DEFAULT_TILE_INTENSITY;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;

/// Records a press of `tile` at intensity `press`, or with None its release, played somewhere
/// else, such as on a MIDI keyboard, while overdubbing, at the same step a grid press would land
/// on. The note already sounded, so the tile is not struck, but it is down, as a held pad is, from
/// the key's press to its release; with several keys down on the tile, its release is the last key-up. False when it
/// records nothing.
pub(crate) fn record_outside_tile(
    state: &mut LooperState,
    tile: usize,
    press: Option<u8>,
    phase: StepPhase,
) -> bool {
    if tile >= TILE_COUNT {
        return false;
    }
    let recording =
        state.mode == LooperMode::Overdub && (press.is_none() || phase != StepPhase::Paused);
    let down = &mut state.keyboard_down[tile];
    match press {
        None => *down = down.saturating_sub(1),
        Some(intensity) if recording => {
            *down = down.saturating_add(1);
            state.tile_intensities[tile] = intensity;
        }
        Some(_) => {}
    }
    let still_down = *down > 0;
    state.tiles = combined_tiles(&down_tiles(state), &state.playback_tiles);
    if !recording || press.is_none() && still_down {
        return false;
    }
    let event = LooperEvent {
        tile,
        kind: if press.is_some() {
            LooperEventKind::Press
        } else {
            LooperEventKind::Release
        },
        intensity: press.unwrap_or(DEFAULT_TILE_INTENSITY),
    };
    record_event(state, event, phase);
    true
}

/// Puts an event played now on the nearest step. While the transport runs that is the step
/// sounding now in its first half, and the next step in its second half, which then skips the
/// event once on this pass because it already sounded live. While stopped it is the step the
/// loop waits on; a paused loop records no press, as they would all land on that one. A release that would share a step with its press goes one step later, so
/// a short note still sounds. A release whose press was not recorded, as of a key down since
/// before punching in, is not kept.
pub(super) fn record_event(state: &mut LooperState, event: LooperEvent, phase: StepPhase) {
    let recorded = match event.kind {
        LooperEventKind::Press => phase != StepPhase::Paused,
        LooperEventKind::Release => state.recorded_presses[event.tile],
    };
    if !recorded {
        return;
    }
    let length = state.length_steps.clamp(1, state.steps.len().max(1));
    let next = state.step_index % length;
    let sounding = (next + length - 1) % length;
    let mut step = match phase {
        StepPhase::FirstHalf => sounding,
        StepPhase::SecondHalf => (sounding + 1) % length,
        StepPhase::Stopped | StepPhase::Paused => next,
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
        // It moves with its press, should the loop jump before the press's step: a marked press
        // whose release is not marked yet.
        let marks = |step: usize, kind| {
            let of_tile = state.skip_once.iter().filter(|(marked, one)| {
                usize::from(*marked) == step && one.tile == event.tile && one.kind == kind
            });
            of_tile.count()
        };
        let after = (step + 1) % length;
        ahead = marks(step, LooperEventKind::Press) > marks(after, LooperEventKind::Release);
        step = after;
    }
    let Some(events) = state.steps.get_mut(step) else {
        return;
    };
    if events.len() >= MAX_EVENTS_PER_STEP {
        return;
    }
    events.push(event);
    if event.kind == LooperEventKind::Press {
        state.recorded_presses[event.tile] = true;
        state.recorded_press_steps[event.tile] = u8::try_from(step).unwrap_or(u8::MAX);
    } else {
        state.recorded_presses[event.tile] = false;
    }
    if ahead && state.skip_once.len() < SKIP_ONCE_SLOTS {
        state.skip_once.extend(skip_mark(step, &event));
    }
}

fn skip_mark(step: usize, event: &LooperEvent) -> Option<SkipOnce> {
    Some((u8::try_from(step).ok()?, *event))
}

/// True, and forgets the mark, when `event` on `step` already sounded live on this pass.
pub(super) fn take_skip_once(
    skip_once: &mut Vec<SkipOnce>,
    step: usize,
    event: &LooperEvent,
) -> bool {
    let Some(index) = skip_once
        .iter()
        .position(|mark| Some(*mark) == skip_mark(step, event))
    else {
        return false;
    };
    skip_once.remove(index);
    true
}

/// Before the loop jumps, records the release of every press it is still recording, in time with
/// `phase`, so the press keeps the length it had; its key stays down. A press recorded ahead on the
/// step to come jumps with it and goes on recording.
pub(super) fn end_presses_played(state: &mut LooperState, phase: StepPhase) {
    for tile in 0..TILE_COUNT {
        let ahead = state
            .skip_once
            .iter()
            .any(|(_, event)| event.tile == tile && event.kind == LooperEventKind::Press);
        if !ahead {
            end_press(state, tile, phase);
        }
    }
}

/// Records the release of `tile`'s press now, as a finger-up would, if it is still being recorded.
fn end_press(state: &mut LooperState, tile: usize, phase: StepPhase) {
    let release = LooperEvent {
        tile,
        kind: LooperEventKind::Release,
        intensity: DEFAULT_TILE_INTENSITY,
    };
    record_event(state, release, phase);
    state.recorded_presses[tile] = false;
}

/// Switches to `mode`; punching out with pads or keyboard keys still down records their
/// releases now, so no recorded press plays on pass after pass without an end, and forgets every
/// recorded press, so a key let up after punching back in records no lone release. The keys stay
/// down until they are let up.
pub(super) fn punch(mut state: LooperState, mode: LooperMode, phase: StepPhase) -> LooperState {
    if state.mode == LooperMode::Overdub && mode == LooperMode::Play {
        for tile in 0..TILE_COUNT {
            end_press(&mut state, tile, phase);
        }
    }
    LooperState { mode, ..state }
}
