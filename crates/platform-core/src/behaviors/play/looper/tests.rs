use super::*;

fn context() -> BehaviorContext {
    BehaviorContext::new(120.0)
}

#[test]
fn init_exposes_overdub_length_and_clear_menu() {
    let state = looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    assert_eq!(state.mode.as_str(), "overdub");
    assert_eq!(looper_init(Value::Null).unwrap().mode.as_str(), "overdub");
    assert_eq!(state.length_steps, 4);
    assert_eq!(state.steps.len(), 4);
    let menu = looper_config_menu();
    assert_eq!(menu[0].key, "toggleMode");
    assert_eq!(menu[0].label, "Punch In/Out");
    assert_eq!(menu[1].key, "lengthSteps");
    assert_eq!(menu[2].key, "clearLoop");
    assert_eq!(
        grid_interaction_for_looper(),
        Some(GridInteraction::Momentary)
    );
}

#[test]
fn play_mode_behaves_like_keys_without_recording() {
    let mut context = context();
    let state = looper_init(serde_json::json!({ "mode": "play" })).unwrap();
    let state = looper_on_input(state, DeviceInput::GridPress { x: 1, y: 2 }, &mut context);
    let index = grid_index(1, 2);
    assert!(state.tiles[index]);
    assert!(state.held_tiles[index]);
    assert!(state.steps.iter().all(Vec::is_empty));

    let state = looper_on_input(state, DeviceInput::GridRelease { x: 1, y: 2 }, &mut context);
    assert!(!state.tiles[index]);
    assert_eq!(state.trigger_types[index], TileTriggerType::Deactivate);
}

#[test]
fn overdub_records_and_replays_press_release_events() {
    let mut context = context();
    let mut state =
        looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 2 })).unwrap();
    state = looper_on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    let index = grid_index(2, 3);
    assert_eq!(state.steps[0].len(), 1);
    state = looper_on_tick(state, &mut context);
    state = looper_on_input(state, DeviceInput::GridRelease { x: 2, y: 3 }, &mut context);
    assert_eq!(state.steps[1].len(), 1);

    state = looper_on_tick(state, &mut context);
    assert!(!state.playback_tiles[index]);
    assert!(!state.tiles[index]);
    assert_eq!(state.trigger_types[index], TileTriggerType::Deactivate);

    state = looper_on_tick(state, &mut context);
    assert!(state.playback_tiles[index]);
    assert!(state.tiles[index]);
    assert_eq!(state.trigger_types[index], TileTriggerType::Activate);
}

#[test]
fn outside_notes_record_into_the_sounding_step_without_holding_the_tile() {
    let mut context = context();
    let mut state =
        looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = looper_on_tick(state, &mut context);
    state = looper_on_tick(state, &mut context);
    let tile = grid_index(1, 2);

    assert!(record_outside_tile(
        &mut state,
        tile,
        true,
        StepPhase::FirstHalf
    ));
    assert!(record_outside_tile(
        &mut state,
        tile,
        false,
        StepPhase::FirstHalf
    ));
    assert!(!state.held_tiles[tile] && !state.tiles[tile]);
    let press = LooperEvent {
        tile,
        kind: LooperEventKind::Press,
    };
    let release = LooperEvent {
        tile,
        kind: LooperEventKind::Release,
    };
    assert_eq!(state.steps[1], vec![press]);
    assert_eq!(
        state.steps[2],
        vec![release],
        "a same-step release moves on"
    );

    for _ in 0..3 {
        state = looper_on_tick(state, &mut context);
        assert!(!state.tiles[tile], "this pass already sounded the note");
    }
    state = looper_on_tick(state, &mut context);
    assert!(state.tiles[tile], "the next pass plays it");
    assert_eq!(state.trigger_types[tile], TileTriggerType::Activate);

    state.mode = LooperMode::Play;
    assert!(!record_outside_tile(
        &mut state,
        tile,
        true,
        StepPhase::FirstHalf
    ));
}

#[test]
fn clear_loop_preserves_live_holds_and_releases_playback_only_tiles() {
    let mut context = context();
    let mut state =
        looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 2 })).unwrap();
    let live = grid_index(1, 1);
    let looped = grid_index(2, 2);
    state.held_tiles[live] = true;
    state.playback_tiles[looped] = true;
    state.tiles[live] = true;
    state.tiles[looped] = true;
    state.steps[0].push(LooperEvent {
        tile: looped,
        kind: LooperEventKind::Press,
    });

    let state = looper_on_input(
        state,
        DeviceInput::BehaviorAction(crate::behavior::BehaviorActionInput {
            action_type: "clearLoop".into(),
        }),
        &mut context,
    );
    assert!(state.tiles[live]);
    assert!(!state.tiles[looped]);
    assert_eq!(state.trigger_types[looped], TileTriggerType::Deactivate);
    assert!(state.steps.iter().all(Vec::is_empty));
}

#[test]
fn serialized_state_stores_sequence_without_live_holds() {
    let mut context = context();
    let state = looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 2 })).unwrap();
    let state = looper_on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    let serialized = looper_serialize(&state).unwrap();
    assert_eq!(serialized["mode"], "overdub");
    assert_eq!(serialized["lengthSteps"], 2);
    assert!(serialized.get("stepIndex").is_none());
    assert!(serialized.get("heldTiles").is_none());
    assert!(serialized.get("playbackTiles").is_none());
    assert_eq!(serialized["steps"][0].as_array().unwrap().len(), 1);

    let restored = looper_deserialize(serialized).unwrap();
    assert!(restored.tiles.iter().all(|tile| !tile));
    assert!(restored.held_tiles.iter().all(|tile| !tile));
    assert_eq!(restored.steps[0].len(), 1);
}

#[test]
fn set_mode_action_switches_recording_without_clearing_sequence() {
    let mut context = context();
    let mut state = looper_init(Value::Null).unwrap();
    state = looper_on_input(
        state,
        DeviceInput::BehaviorAction(crate::behavior::BehaviorActionInput {
            action_type: "setMode:play".into(),
        }),
        &mut context,
    );
    assert_eq!(state.mode.as_str(), "play");
    state = looper_on_input(state, DeviceInput::GridPress { x: 1, y: 1 }, &mut context);
    assert!(state.steps.iter().all(Vec::is_empty));

    state = looper_on_input(
        state,
        DeviceInput::BehaviorAction(crate::behavior::BehaviorActionInput {
            action_type: "setMode:overdub".into(),
        }),
        &mut context,
    );
    state = looper_on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
    assert_eq!(state.mode.as_str(), "overdub");
    assert_eq!(state.steps[0].len(), 1);
}

#[test]
fn toggle_mode_action_switches_recording_without_clearing_sequence_or_phase() {
    let mut context = context();
    let mut state = looper_init(Value::Null).unwrap();
    state.step_index = 1;
    state.steps[0].push(LooperEvent {
        tile: grid_index(1, 1),
        kind: LooperEventKind::Press,
    });
    state = looper_on_input(
        state,
        DeviceInput::BehaviorAction(crate::behavior::BehaviorActionInput {
            action_type: "toggleMode".into(),
        }),
        &mut context,
    );
    assert_eq!(state.mode.as_str(), "play");
    assert_eq!(state.step_index, 1);
    assert_eq!(state.steps[0].len(), 1);

    state = looper_on_input(
        state,
        DeviceInput::BehaviorAction(crate::behavior::BehaviorActionInput {
            action_type: "toggleMode".into(),
        }),
        &mut context,
    );
    assert_eq!(state.mode.as_str(), "overdub");
    assert_eq!(state.step_index, 1);
    assert_eq!(state.steps[0].len(), 1);
}

#[test]
fn reset_transport_phase_restarts_playback_and_preserves_loop_state() {
    let mut state = looper_init(serde_json::json!({
        "mode": "play",
        "lengthSteps": 4
    }))
    .unwrap();
    let live = grid_index(1, 1);
    let looped = grid_index(2, 2);
    state.held_tiles[live] = true;
    state.playback_tiles[looped] = true;
    state.tiles = combined_tiles(&state.held_tiles, &state.playback_tiles);
    state.step_index = 3;
    state.steps[2].push(LooperEvent {
        tile: looped,
        kind: LooperEventKind::Press,
    });
    let steps = state.steps.clone();
    let held_tiles = state.held_tiles.clone();

    reset_transport_phase(&mut state);

    assert_eq!(state.step_index, 0);
    assert!(state.playback_tiles.iter().all(|tile| !tile));
    assert_eq!(state.tiles, held_tiles);
    assert_eq!(state.trigger_types[looped], TileTriggerType::Deactivate);
    assert_eq!(state.trigger_types[live], TileTriggerType::Stable);
    assert_eq!(state.steps, steps);
    assert_eq!(state.mode.as_str(), "play");
    assert_eq!(state.length_steps, 4);
    assert_eq!(state.held_tiles, held_tiles);
}

#[test]
fn saved_looper_modes_load_and_save_back_unchanged() {
    for mode in ["overdub", "play"] {
        let state = looper_deserialize(serde_json::json!({ "mode": mode })).unwrap();
        assert_eq!(looper_serialize(&state).unwrap()["mode"], mode);
        assert_eq!(serde_json::to_value(&state).unwrap()["mode"], mode);
    }
    for unknown in [serde_json::json!("Play"), serde_json::json!(3)] {
        let state = looper_deserialize(serde_json::json!({ "mode": unknown })).unwrap();
        assert_eq!(state.mode, LooperMode::Overdub);
    }
}

fn press(tile: usize) -> LooperEvent {
    LooperEvent {
        tile,
        kind: LooperEventKind::Press,
    }
}

fn release(tile: usize) -> LooperEvent {
    LooperEvent {
        tile,
        kind: LooperEventKind::Release,
    }
}

fn phase_context(phase: StepPhase) -> BehaviorContext {
    BehaviorContext {
        step_phase: phase,
        ..context()
    }
}

#[test]
fn presses_while_stopped_land_on_the_step_the_playhead_waits_on() {
    let mut context = context();
    let mut state =
        looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = looper_on_tick(state, &mut context);
    state = looper_on_tick(state, &mut context);
    let (key, grid) = (grid_index(3, 4), grid_index(2, 2));

    assert!(record_outside_tile(
        &mut state,
        key,
        true,
        StepPhase::Stopped
    ));
    state = looper_on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);

    assert_eq!(state.steps[2], vec![press(key), press(grid)]);
    state = looper_on_tick(state, &mut context);
    assert!(state.tiles[key], "the next step plays it");
}

#[test]
fn a_press_in_the_first_half_of_a_step_lands_on_that_step() {
    for keyboard in [false, true] {
        let mut context = phase_context(StepPhase::FirstHalf);
        let mut state =
            looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
        state = looper_on_tick(state, &mut context);
        let tile = grid_index(2, 2);
        state = if keyboard {
            record_outside_tile(&mut state, tile, true, StepPhase::FirstHalf);
            record_outside_tile(&mut state, tile, false, StepPhase::FirstHalf);
            state
        } else {
            let state = looper_on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
            looper_on_input(state, DeviceInput::GridRelease { x: 2, y: 2 }, &mut context)
        };

        assert_eq!(state.steps[0], vec![press(tile)], "keyboard {keyboard}");
        assert_eq!(state.steps[1], vec![release(tile)], "keyboard {keyboard}");
        for _ in 0..3 {
            state = looper_on_tick(state, &mut context);
            assert!(
                !state.tiles[tile],
                "keyboard {keyboard}: not replayed this pass"
            );
        }
        state = looper_on_tick(state, &mut context);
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
            looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
        state = looper_on_tick(state, &mut context);
        let tile = grid_index(2, 2);
        state = if keyboard {
            record_outside_tile(&mut state, tile, true, StepPhase::SecondHalf);
            record_outside_tile(&mut state, tile, false, StepPhase::SecondHalf);
            state
        } else {
            let state = looper_on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
            looper_on_input(state, DeviceInput::GridRelease { x: 2, y: 2 }, &mut context)
        };

        assert_eq!(state.steps[1], vec![press(tile)], "keyboard {keyboard}");
        assert_eq!(
            state.steps[2],
            vec![release(tile)],
            "keyboard {keyboard}: the release stays after its press"
        );
        for _ in 0..4 {
            state = looper_on_tick(state, &mut context);
            assert!(!state.tiles[tile], "keyboard {keyboard}: no double hit");
        }
        state = looper_on_tick(state, &mut context);
        assert!(
            state.tiles[tile],
            "keyboard {keyboard}: the next pass plays it"
        );
        assert_eq!(state.trigger_types[tile], TileTriggerType::Activate);
        state = looper_on_tick(state, &mut context);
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
        looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = looper_on_tick(state, &mut context);
    let tile = grid_index(2, 2);
    state = looper_on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
    for _ in 0..4 {
        state = looper_on_tick(state, &mut context);
        assert!(state.tiles[tile], "held");
    }
    state = looper_on_input(state, DeviceInput::GridRelease { x: 2, y: 2 }, &mut context);
    assert_eq!(state.steps[1], vec![release(tile)]);
    state = looper_on_tick(state, &mut context);
    assert!(!state.tiles[tile], "dark at the release's step");
    assert_eq!(state.trigger_types[tile], TileTriggerType::Deactivate);
    for _ in 0..2 {
        state = looper_on_tick(state, &mut context);
        assert!(!state.tiles[tile], "and stays dark");
    }
}

/// A keyboard key held past the loop's wrap, as a pad held down: the loop's replay of its press
/// neither strikes it again nor ends it a step later; its release ends it then and there.
#[test]
fn a_keyboard_key_held_past_the_wrap_plays_on_until_its_release() {
    let mut context = phase_context(StepPhase::FirstHalf);
    let mut state =
        looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = looper_on_tick(state, &mut context);
    let tile = grid_index(2, 2);
    assert!(record_outside_tile(
        &mut state,
        tile,
        true,
        StepPhase::FirstHalf
    ));
    let mut triggers = Vec::new();
    for _ in 0..6 {
        state = looper_on_tick(state, &mut context);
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
        false,
        StepPhase::FirstHalf
    ));
    assert!(!state.tiles[tile]);
    state = looper_on_tick(state, &mut context);
    assert!(!state.tiles[tile]);
}

/// No recorded press plays on pass after pass without an end.
#[test]
fn punching_out_with_a_key_down_records_its_release() {
    let mut context = context();
    let mut state =
        looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = looper_on_input(state, DeviceInput::GridPress { x: 0, y: 0 }, &mut context);
    state = looper_on_tick(state, &mut context);
    let punch_out = crate::behavior::BehaviorActionInput {
        action_type: "toggleMode".into(),
    };
    state = looper_on_input(state, DeviceInput::BehaviorAction(punch_out), &mut context);
    assert_eq!(state.mode, LooperMode::Play);
    state = looper_on_input(state, DeviceInput::GridRelease { x: 0, y: 0 }, &mut context);
    let lit = (0..12)
        .filter(|_| {
            state = looper_on_tick(state.clone(), &mut context);
            state.tiles[0]
        })
        .count();
    assert!((1..12).contains(&lit), "lit on {lit} of 12 steps");
}

/// A keyboard key recorded before a punch-out records its release there, as a pad does, and let
/// up after punching back in records no lone release.
#[test]
fn punching_out_forgets_recorded_presses() {
    let mut context = context();
    let mut state =
        looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    let tile = grid_index(3, 4);
    assert!(record_outside_tile(
        &mut state,
        tile,
        true,
        StepPhase::Stopped
    ));
    for _ in 0..2 {
        let punch = crate::behavior::BehaviorActionInput {
            action_type: "toggleMode".into(),
        };
        state = looper_on_input(state, DeviceInput::BehaviorAction(punch), &mut context);
    }
    assert_eq!(state.mode, LooperMode::Overdub);
    state = looper_on_tick(state, &mut context);
    record_outside_tile(&mut state, tile, false, StepPhase::Stopped);
    assert_eq!(state.steps[0], vec![press(tile)]);
    assert_eq!(state.steps[1], vec![release(tile)]);
    assert!(state.steps[2..].iter().all(Vec::is_empty));
}

mod keyboard_keys;
mod length;
