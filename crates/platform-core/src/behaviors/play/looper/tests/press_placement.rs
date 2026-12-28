use super::*;

#[test]
fn presses_while_stopped_land_on_the_step_the_playhead_waits_on() {
    let mut context = context();
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = LooperState::on_tick(state, &mut context);
    state = LooperState::on_tick(state, &mut context);
    let (key, grid) = (grid_index(3, 4), grid_index(2, 2));

    assert!(record_outside_tile(
        &mut state,
        key,
        Some(DEFAULT_TILE_INTENSITY),
        StepPhase::Stopped
    ));
    state = LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);

    assert_eq!(state.steps[2], vec![press(key), press(grid)]);
    state = LooperState::on_tick(state, &mut context);
    assert!(state.tiles[key], "the next step plays it");
}

#[test]
fn a_press_in_the_first_half_of_a_step_lands_on_that_step() {
    for keyboard in [false, true] {
        let mut context = phase_context(StepPhase::FirstHalf);
        let mut state =
            LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
        state = LooperState::on_tick(state, &mut context);
        let tile = grid_index(2, 2);
        state = if keyboard {
            record_outside_tile(
                &mut state,
                tile,
                Some(DEFAULT_TILE_INTENSITY),
                StepPhase::FirstHalf,
            );
            record_outside_tile(&mut state, tile, None, StepPhase::FirstHalf);
            state
        } else {
            let state =
                LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
            LooperState::on_input(state, DeviceInput::GridRelease { x: 2, y: 2 }, &mut context)
        };

        assert_eq!(state.steps[0], vec![press(tile)], "keyboard {keyboard}");
        assert_eq!(state.steps[1], vec![release(tile)], "keyboard {keyboard}");
        for _ in 0..3 {
            state = LooperState::on_tick(state, &mut context);
            assert!(
                !state.tiles[tile],
                "keyboard {keyboard}: not replayed this pass"
            );
        }
        state = LooperState::on_tick(state, &mut context);
        assert!(
            state.tiles[tile],
            "keyboard {keyboard}: the next pass plays it"
        );
    }
}

#[test]
fn a_press_in_the_second_half_lands_on_the_next_step_and_skips_it_once() {
    for keyboard in [false, true] {
        let mut context = phase_context(StepPhase::SecondHalf);
        let mut state =
            LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
        state = LooperState::on_tick(state, &mut context);
        let tile = grid_index(2, 2);
        state = if keyboard {
            record_outside_tile(
                &mut state,
                tile,
                Some(DEFAULT_TILE_INTENSITY),
                StepPhase::SecondHalf,
            );
            record_outside_tile(&mut state, tile, None, StepPhase::SecondHalf);
            state
        } else {
            let state =
                LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
            LooperState::on_input(state, DeviceInput::GridRelease { x: 2, y: 2 }, &mut context)
        };

        assert_eq!(state.steps[1], vec![press(tile)], "keyboard {keyboard}");
        assert_eq!(
            state.steps[2],
            vec![release(tile)],
            "keyboard {keyboard}: the release stays after its press"
        );
        for _ in 0..4 {
            state = LooperState::on_tick(state, &mut context);
            assert!(!state.tiles[tile], "keyboard {keyboard}: no double hit");
        }
        state = LooperState::on_tick(state, &mut context);
        assert!(
            state.tiles[tile],
            "keyboard {keyboard}: the next pass plays it"
        );
        assert_eq!(state.trigger_types[tile], TileTriggerType::Activate);
        state = LooperState::on_tick(state, &mut context);
        assert!(!state.tiles[tile], "keyboard {keyboard}: and releases it");
    }
}

/// A pad held longer than a pass and let up during its press's step, as the loop plays that press
/// again: its release lands on the next step, which skips it since it already sounded live, and
/// the tile goes dark there rather than staying lit for another pass.
#[test]
fn a_pad_held_over_a_pass_and_let_up_on_its_press_step_goes_dark_on_the_next_step() {
    let mut context = phase_context(StepPhase::FirstHalf);
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = LooperState::on_tick(state, &mut context);
    let tile = grid_index(2, 2);
    state = LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
    for _ in 0..4 {
        state = LooperState::on_tick(state, &mut context);
        assert!(state.tiles[tile], "held");
    }
    state = LooperState::on_input(state, DeviceInput::GridRelease { x: 2, y: 2 }, &mut context);
    assert_eq!(state.steps[1], vec![release(tile)]);
    state = LooperState::on_tick(state, &mut context);
    assert!(!state.tiles[tile], "dark at the release's step");
    assert_eq!(state.trigger_types[tile], TileTriggerType::Deactivate);
    for _ in 0..2 {
        state = LooperState::on_tick(state, &mut context);
        assert!(!state.tiles[tile], "and stays dark");
    }
}

/// A keyboard key held past the loop's wrap, as a pad held down: the loop's replay of its press
/// neither strikes it again nor ends it a step later; its release ends it then and there.
#[test]
fn a_keyboard_key_held_past_the_wrap_plays_on_until_its_release() {
    let mut context = phase_context(StepPhase::FirstHalf);
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = LooperState::on_tick(state, &mut context);
    let tile = grid_index(2, 2);
    assert!(record_outside_tile(
        &mut state,
        tile,
        Some(DEFAULT_TILE_INTENSITY),
        StepPhase::FirstHalf
    ));
    let mut triggers = Vec::new();
    for _ in 0..6 {
        state = LooperState::on_tick(state, &mut context);
        triggers.push(state.trigger_types[tile]);
    }
    assert!(
        !triggers.contains(&TileTriggerType::Activate)
            && !triggers.contains(&TileTriggerType::Deactivate),
        "{triggers:?}"
    );
    assert!(record_outside_tile(
        &mut state,
        tile,
        None,
        StepPhase::FirstHalf
    ));
    assert!(!state.tiles[tile]);
    state = LooperState::on_tick(state, &mut context);
    assert!(!state.tiles[tile]);
}

/// A pad tapped late in the loop's last step lands on step 0 and sounded live: a restart that
/// keeps playing, such as a resync on that bar, does not play it again on step 0, while after
/// Stop the loop's step 0 plays it as any recorded press.
#[test]
fn a_tap_ahead_of_step_0_is_not_played_again_after_a_restart_but_is_after_stop() {
    for stopped in [false, true] {
        let mut context = phase_context(StepPhase::SecondHalf);
        let mut state =
            LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
        for _ in 0..4 {
            state = LooperState::on_tick(state, &mut context);
        }
        let tile = grid_index(2, 2);
        state = LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
        state = LooperState::on_input(state, DeviceInput::GridRelease { x: 2, y: 2 }, &mut context);
        assert_eq!(state.steps[0], vec![press(tile)]);
        if stopped {
            LooperState::forget_presses_ahead(&mut state);
        }
        LooperState::reset_transport_phase(&mut state);
        state = LooperState::on_tick(state, &mut context);
        assert_eq!(state.tiles[tile], stopped, "stopped {stopped}");
    }
}

/// A restart takes the loop back to step 0 under a tap that sounded just ahead of a later step: it
/// sounded for the step that comes, so it moves there and is not played again on this pass.
#[test]
fn a_restart_takes_a_tap_ahead_of_a_later_step_to_step_0() {
    let mut context = phase_context(StepPhase::SecondHalf);
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = LooperState::on_tick(state, &mut context);
    let tile = grid_index(2, 2);
    state = LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
    state = LooperState::on_input(state, DeviceInput::GridRelease { x: 2, y: 2 }, &mut context);
    assert_eq!(state.steps[1], vec![press(tile)]);
    LooperState::reset_transport_phase(&mut state);
    assert_eq!(state.steps[0], vec![press(tile)]);
    assert_eq!(state.steps[1], vec![release(tile)]);
    state = LooperState::on_tick(state, &mut context);
    assert!(!state.tiles[tile], "it sounded live");
    for _ in 0..4 {
        state = LooperState::on_tick(state, &mut context);
    }
    assert!(state.tiles[tile], "the next pass plays it");
}
