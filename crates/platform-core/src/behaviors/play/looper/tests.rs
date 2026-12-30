use super::*;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

/// Presses `tile` at intensity `press`, or with None lets it go, in `phase` of the step.
fn play(state: &mut LooperState, tile: usize, press: Option<u8>, phase: StepPhase) {
    let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
    let input = match press {
        Some(_) => DeviceInput::GridPress { x, y },
        None => DeviceInput::GridRelease { x, y },
    };
    let mut context = phase_context(phase);
    context.press_intensity = press;
    *state = LooperState::on_input(state.clone(), input, &mut context);
}

#[test]
fn init_exposes_overdub_length_and_clear_menu() {
    let state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    assert_eq!(state.mode.as_str(), "overdub");
    assert_eq!(
        LooperState::init(Value::Null).unwrap().mode.as_str(),
        "overdub"
    );
    assert_eq!(state.length_steps, 4);
    assert_eq!(state.steps.len(), 4);
    let menu = LooperState::config_menu();
    assert_eq!(menu[0].key, "toggleMode");
    assert_eq!(menu[0].label, "Punch In/Out");
    assert_eq!(menu[1].key, "lengthSteps");
    assert_eq!(menu[2].key, "clearLoop");
}

#[test]
fn play_mode_behaves_like_keys_without_recording() {
    let mut context = context();
    let state = LooperState::init(serde_json::json!({ "mode": "play" })).unwrap();
    let state = LooperState::on_input(state, DeviceInput::GridPress { x: 1, y: 2 }, &mut context);
    let index = grid_index(1, 2);
    assert!(state.tiles[index]);
    assert!(state.held_tiles[index]);
    assert!(state.steps.iter().all(Vec::is_empty));

    let state = LooperState::on_input(state, DeviceInput::GridRelease { x: 1, y: 2 }, &mut context);
    assert!(!state.tiles[index]);
    assert_eq!(state.trigger_types[index], TileTriggerType::Deactivate);
}

#[test]
fn overdub_records_and_replays_press_release_events() {
    let mut context = context();
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 2 })).unwrap();
    state = LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    let index = grid_index(2, 3);
    assert_eq!(state.steps[0].len(), 1);
    state = LooperState::on_tick(state, &mut context);
    state = LooperState::on_input(state, DeviceInput::GridRelease { x: 2, y: 3 }, &mut context);
    assert_eq!(state.steps[1].len(), 1);

    state = LooperState::on_tick(state, &mut context);
    assert!(!state.playback_tiles[index]);
    assert!(!state.tiles[index]);
    assert_eq!(state.trigger_types[index], TileTriggerType::Deactivate);

    state = LooperState::on_tick(state, &mut context);
    assert!(state.playback_tiles[index]);
    assert!(state.tiles[index]);
    assert_eq!(state.trigger_types[index], TileTriggerType::Activate);
}

#[test]
fn clear_loop_preserves_live_holds_and_releases_playback_only_tiles() {
    let mut context = context();
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 2 })).unwrap();
    let live = grid_index(1, 1);
    let looped = grid_index(2, 2);
    state.held_tiles[live] = true;
    state.playback_tiles[looped] = true;
    state.tiles[live] = true;
    state.tiles[looped] = true;
    state.steps[0].push(LooperEvent {
        tile: looped,
        kind: LooperEventKind::Press,
        intensity: DEFAULT_TILE_INTENSITY,
    });

    let state = LooperState::on_input(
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
    let state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 2 })).unwrap();
    let state = LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    let serialized = LooperState::save(&state).unwrap();
    assert_eq!(serialized["mode"], "overdub");
    assert_eq!(serialized["lengthSteps"], 2);
    assert!(serialized.get("stepIndex").is_none());
    assert!(serialized.get("heldTiles").is_none());
    assert!(serialized.get("playbackTiles").is_none());
    assert_eq!(serialized["steps"][0].as_array().unwrap().len(), 1);

    let restored = LooperState::restore(serialized).unwrap();
    assert!(restored.tiles.iter().all(|tile| !tile));
    assert!(restored.held_tiles.iter().all(|tile| !tile));
    assert_eq!(restored.steps[0].len(), 1);
}

#[test]
fn set_mode_action_switches_recording_without_clearing_sequence() {
    let mut context = context();
    let mut state = LooperState::init(Value::Null).unwrap();
    state = LooperState::on_input(
        state,
        DeviceInput::BehaviorAction(crate::behavior::BehaviorActionInput {
            action_type: "setMode:play".into(),
        }),
        &mut context,
    );
    assert_eq!(state.mode.as_str(), "play");
    state = LooperState::on_input(state, DeviceInput::GridPress { x: 1, y: 1 }, &mut context);
    assert!(state.steps.iter().all(Vec::is_empty));

    state = LooperState::on_input(
        state,
        DeviceInput::BehaviorAction(crate::behavior::BehaviorActionInput {
            action_type: "setMode:overdub".into(),
        }),
        &mut context,
    );
    state = LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut context);
    assert_eq!(state.mode.as_str(), "overdub");
    assert_eq!(state.steps[0].len(), 1);
}

#[test]
fn toggle_mode_action_switches_recording_without_clearing_sequence_or_phase() {
    let mut context = context();
    let mut state = LooperState::init(Value::Null).unwrap();
    state.step_index = 1;
    state.steps[0].push(LooperEvent {
        tile: grid_index(1, 1),
        kind: LooperEventKind::Press,
        intensity: DEFAULT_TILE_INTENSITY,
    });
    state = LooperState::on_input(
        state,
        DeviceInput::BehaviorAction(crate::behavior::BehaviorActionInput {
            action_type: "toggleMode".into(),
        }),
        &mut context,
    );
    assert_eq!(state.mode.as_str(), "play");
    assert_eq!(state.step_index, 1);
    assert_eq!(state.steps[0].len(), 1);

    state = LooperState::on_input(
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
    let mut state = LooperState::init(serde_json::json!({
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
        intensity: DEFAULT_TILE_INTENSITY,
    });
    let steps = state.steps.clone();
    let held_tiles = state.held_tiles.clone();

    LooperState::reset_transport_phase(&mut state);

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
        let state = LooperState::restore(serde_json::json!({ "mode": mode })).unwrap();
        assert_eq!(LooperState::save(&state).unwrap()["mode"], mode);
        assert_eq!(serde_json::to_value(&state).unwrap()["mode"], mode);
    }
    for unknown in [serde_json::json!("Play"), serde_json::json!(3)] {
        let state = LooperState::restore(serde_json::json!({ "mode": unknown })).unwrap();
        assert_eq!(state.mode, LooperMode::Overdub);
    }
}

#[test]
fn one_unreadable_saved_field_keeps_the_rest_of_the_loop() {
    let saved = serde_json::json!({
        "mode": "play",
        "lengthSteps": 4,
        "steps": [[{ "tile": 9, "kind": "press" }, { "tile": 1, "kind": "hold" }], 7, [], []],
    });
    let state = LooperState::restore(saved.clone()).unwrap();
    assert_eq!(state.steps, [vec![press(9)], vec![], vec![], vec![]]);
    for (key, odd) in [
        ("mode", serde_json::json!(3)),
        ("lengthSteps", serde_json::json!("4")),
    ] {
        let mut edited = saved.clone();
        edited[key] = odd;
        let state = LooperState::restore(edited).unwrap();
        assert_eq!(state.steps[0], [press(9)], "{key}");
    }
    let state = LooperState::restore(serde_json::json!({ "lengthSteps": 4, "stepIndex": -1 }));
    assert_eq!(state.unwrap().length_steps, 4);

    let valid = serde_json::json!({
        "mode": "play",
        "lengthSteps": 2,
        "steps": [[{ "tile": 9, "kind": "press" }], [{ "tile": 9, "kind": "release" }]],
    });
    let state = LooperState::restore(valid.clone()).unwrap();
    assert_eq!(LooperState::save(&state).unwrap(), valid);
}

fn press(tile: usize) -> LooperEvent {
    LooperEvent {
        tile,
        kind: LooperEventKind::Press,
        intensity: DEFAULT_TILE_INTENSITY,
    }
}

fn release(tile: usize) -> LooperEvent {
    LooperEvent {
        tile,
        kind: LooperEventKind::Release,
        intensity: DEFAULT_TILE_INTENSITY,
    }
}

fn phase_context(phase: StepPhase) -> BehaviorContext {
    BehaviorContext {
        step_phase: phase,
        ..context()
    }
}

/// No recorded press plays on pass after pass without an end.
#[test]
fn punching_out_with_a_key_down_records_its_release() {
    let mut context = context();
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = LooperState::on_input(state, DeviceInput::GridPress { x: 0, y: 0 }, &mut context);
    state = LooperState::on_tick(state, &mut context);
    let punch_out = crate::behavior::BehaviorActionInput {
        action_type: "toggleMode".into(),
    };
    state = LooperState::on_input(state, DeviceInput::BehaviorAction(punch_out), &mut context);
    assert_eq!(state.mode, LooperMode::Play);
    state = LooperState::on_input(state, DeviceInput::GridRelease { x: 0, y: 0 }, &mut context);
    let lit = (0..12)
        .filter(|_| {
            state = LooperState::on_tick(state.clone(), &mut context);
            state.tiles[0]
        })
        .count();
    assert!((1..12).contains(&lit), "lit on {lit} of 12 steps");
}

/// A press recorded before a punch-out records its release there, and let up after punching back in
/// records no lone release.
#[test]
fn punching_out_forgets_recorded_presses() {
    let mut context = context();
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    let tile = grid_index(3, 4);
    play(
        &mut state,
        tile,
        Some(DEFAULT_TILE_INTENSITY),
        StepPhase::Stopped,
    );
    for _ in 0..2 {
        let punch = crate::behavior::BehaviorActionInput {
            action_type: "toggleMode".into(),
        };
        state = LooperState::on_input(state, DeviceInput::BehaviorAction(punch), &mut context);
    }
    assert_eq!(state.mode, LooperMode::Overdub);
    state = LooperState::on_tick(state, &mut context);
    play(&mut state, tile, None, StepPhase::Stopped);
    assert_eq!(state.steps[0], vec![press(tile)]);
    assert_eq!(state.steps[1], vec![release(tile)]);
    assert!(state.steps[2..].iter().all(Vec::is_empty));
}

mod intensity;
mod length;
mod press_placement;

/// A press of a dark tile ends the tile's last note first; on a tile the loop holds lit, or at a
/// release, the Looper ends none.
#[test]
fn a_press_of_a_dark_tile_ends_its_last_note_first() {
    let mut state = LooperState::init(Value::Null).unwrap();
    state.playback_tiles[grid_index(4, 1)] = true;
    state.tiles[grid_index(4, 1)] = true;
    for (input, ended) in [
        (DeviceInput::GridPress { x: 2, y: 3 }, vec![(2, 3)]),
        (DeviceInput::GridRelease { x: 2, y: 3 }, vec![]),
        (DeviceInput::GridPress { x: 4, y: 1 }, vec![]),
    ] {
        let mut context = BehaviorContext::new();
        state = LooperState::on_input(state, input, &mut context);
        assert_eq!(context.ended_tiles, ended);
    }
}

/// A press late in a step is recorded on the step to come, which must not play it again, also
/// where a restart comes in between.
#[test]
fn a_restart_keeps_the_recording_and_a_press_that_played_ahead() {
    let mut state = LooperState::init(Value::Null).unwrap();
    let mut context = BehaviorContext {
        step_phase: StepPhase::SecondHalf,
        ..BehaviorContext::new()
    };
    state = LooperState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert_eq!(state.skip_once.len(), 1);
    let mut restarted = LooperState::init(Value::Null).unwrap();

    LooperState::keep_handmade(&mut restarted, state.clone());

    assert_eq!(restarted.steps, state.steps);
    assert_eq!(restarted.skip_once, state.skip_once);
    assert_eq!(restarted.held_tiles, state.held_tiles);
    assert_eq!(restarted.recorded_presses, state.recorded_presses);
    assert_eq!(restarted.recorded_press_steps, state.recorded_press_steps);
}
