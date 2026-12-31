use super::*;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

fn playing() -> BehaviorContext {
    BehaviorContext {
        step_phase: crate::StepPhase::FirstHalf,
        ..BehaviorContext::new()
    }
}

#[test]
fn init_and_config_match_legacy_contract() {
    let immediate = KeysState::init(Value::Null).unwrap();
    assert_eq!(immediate.tiles.len(), TILE_COUNT);
    assert!(immediate.tiles.iter().all(|tile| !tile));
    assert_eq!(immediate.quantize, KeysQuantize::Immediate);

    let step = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
    assert_eq!(step.quantize, KeysQuantize::Step);
    let unreadable = KeysState::init(serde_json::json!({ "quantize": "bar" })).unwrap();
    assert_eq!(unreadable.quantize, KeysQuantize::Immediate);

    let menu = KeysState::config_menu();
    assert_eq!(menu.len(), 1);
    assert_eq!(menu[0].key, "quantize");
}

#[test]
fn immediate_press_release_updates_tiles_and_trigger_types() {
    let state = KeysState::init(Value::Null).unwrap();
    let mut context = context();
    let pressed = KeysState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    let index = grid_index(2, 3);
    assert!(pressed.tiles[index]);
    assert!(pressed.held_tiles[index]);
    assert_eq!(pressed.trigger_types[index], TileTriggerType::Activate);

    let released = KeysState::on_input(
        pressed,
        DeviceInput::GridRelease { x: 2, y: 3 },
        &mut context,
    );
    assert!(!released.tiles[index]);
    assert!(!released.held_tiles[index]);
    assert_eq!(released.trigger_types[index], TileTriggerType::Deactivate);
}

#[test]
fn a_saved_held_key_reloads_released_with_its_quantize() {
    let state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
    let mut context = playing();
    let mut held = KeysState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    held = KeysState::on_tick(held, &mut context);
    assert!(held.tiles[grid_index(2, 3)]);

    let restored =
        KeysState::restore(crate::behaviors::native_impl::serialize(&held).unwrap()).unwrap();

    assert_eq!(
        restored,
        KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap()
    );
}

#[test]
fn step_mode_applies_held_tiles_on_tick_and_deactivates_releases() {
    let mut context = playing();
    let mut state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
    state = KeysState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    state = KeysState::on_input(state, DeviceInput::GridPress { x: 5, y: 7 }, &mut context);
    assert!(!state.tiles[grid_index(2, 3)]);
    assert!(state.held_tiles[grid_index(2, 3)]);

    let ticked = KeysState::on_tick(state, &mut context);
    assert!(ticked.tiles[grid_index(2, 3)]);
    assert!(ticked.tiles[grid_index(5, 7)]);
    assert_eq!(
        ticked.trigger_types[grid_index(2, 3)],
        TileTriggerType::Activate
    );

    let released = KeysState::on_input(
        ticked,
        DeviceInput::GridRelease { x: 2, y: 3 },
        &mut context,
    );
    let ticked = KeysState::on_tick(released, &mut context);
    assert!(!ticked.tiles[grid_index(2, 3)]);
    assert!(ticked.tiles[grid_index(5, 7)]);
    assert_eq!(
        ticked.trigger_types[grid_index(2, 3)],
        TileTriggerType::Deactivate
    );
}

#[test]
fn step_mode_plays_a_tap_released_before_the_step_for_one_step() {
    let mut context = playing();
    let state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
    let state = KeysState::on_input(state, DeviceInput::GridPress { x: 1, y: 1 }, &mut context);
    let state = KeysState::on_input(state, DeviceInput::GridRelease { x: 1, y: 1 }, &mut context);
    let index = grid_index(1, 1);

    let played = KeysState::on_tick(state, &mut context);
    assert!(played.tiles[index]);
    assert_eq!(played.trigger_types[index], TileTriggerType::Activate);
    let ended = KeysState::on_tick(played, &mut context);
    assert!(!ended.tiles[index]);
    assert_eq!(ended.trigger_types[index], TileTriggerType::Deactivate);
}

#[test]
fn step_mode_plays_a_tap_on_a_still_lit_tile_again_each_step() {
    let mut context = playing();
    let mut state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
    let index = grid_index(1, 1);
    for step in 0..3 {
        state = KeysState::on_input(state, DeviceInput::GridPress { x: 1, y: 1 }, &mut context);
        state = KeysState::on_input(state, DeviceInput::GridRelease { x: 1, y: 1 }, &mut context);
        state = KeysState::on_tick(state, &mut context);
        assert!(state.tiles[index]);
        assert_eq!(
            state.trigger_types[index],
            TileTriggerType::Activate,
            "step {step}"
        );
    }
    state = KeysState::on_input(state, DeviceInput::GridPress { x: 1, y: 1 }, &mut context);
    state = KeysState::on_tick(state, &mut context);
    assert_eq!(state.trigger_types[index], TileTriggerType::Activate);
    state = KeysState::on_tick(state, &mut context);
    assert_eq!(
        state.trigger_types[index],
        TileTriggerType::Stable,
        "a key held on keeps its note"
    );
}

#[test]
fn immediate_tick_sets_stable_and_ignores_invalid_inputs() {
    let mut context = context();
    let state = KeysState::init(Value::Null).unwrap();
    let pressed = KeysState::on_input(
        state.clone(),
        DeviceInput::GridPress { x: 2, y: 3 },
        &mut context,
    );
    let ticked = KeysState::on_tick(pressed, &mut context);
    assert_eq!(
        ticked.trigger_types[grid_index(2, 3)],
        TileTriggerType::Stable
    );

    assert_eq!(
        KeysState::on_input(
            state.clone(),
            DeviceInput::EncoderTurn { delta: 1, id: None },
            &mut context
        ),
        state
    );
    assert_eq!(
        KeysState::on_input(
            state.clone(),
            DeviceInput::GridPress {
                x: GRID_WIDTH,
                y: 0
            },
            &mut context,
        ),
        state
    );
}

#[test]
fn render_and_serialization_match_legacy_contract() {
    let mut state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
    state.tiles[3] = true;
    let model = KeysState::render_model(&state);
    assert_eq!(model.trigger_types.as_ref().unwrap().len(), TILE_COUNT);

    let mut raw = serde_json::to_value(&state).unwrap();
    assert_eq!(raw["quantize"], "step");
    let restored = KeysState::restore(raw.clone()).unwrap();
    assert_eq!(restored.quantize, KeysQuantize::Step);
    assert!(!restored.tiles[3]);
    raw["quantize"] = serde_json::json!("bar");
    let restored = KeysState::restore(raw).unwrap();
    assert_eq!(restored.quantize, KeysQuantize::Immediate);
}

#[test]
fn step_mode_plays_presses_live_while_stopped_and_drops_waiting_taps_at_stop() {
    let mut stopped = context();
    let state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
    let index = grid_index(2, 3);
    let pressed = KeysState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut stopped);
    assert_eq!(stopped.live_tiles, vec![(2, 3, true)]);
    assert!(pressed.tiles[index]);
    assert!(
        !pressed.pressed_tiles[index],
        "nothing waits for the next Play"
    );

    let mut running = playing();
    let released = KeysState::on_input(
        pressed,
        DeviceInput::GridRelease { x: 2, y: 3 },
        &mut running,
    );
    assert_eq!(
        running.live_tiles,
        vec![(2, 3, false)],
        "a live key lets up live"
    );
    assert!(!released.tiles[index]);

    let tapped = KeysState::on_input(
        released,
        DeviceInput::GridPress { x: 4, y: 4 },
        &mut running,
    );
    let mut tapped = KeysState::on_input(
        tapped,
        DeviceInput::GridRelease { x: 4, y: 4 },
        &mut running,
    );
    assert!(tapped.pressed_tiles[grid_index(4, 4)]);
    let mut restarted = tapped.clone();
    KeysState::reset_transport_phase(&mut restarted);
    let ticked = KeysState::on_tick(restarted, &mut running);
    assert!(
        ticked.tiles[grid_index(4, 4)],
        "a restart that keeps playing plays a tap still waiting on its first step"
    );
    KeysState::forget_presses_ahead(&mut tapped);
    KeysState::reset_transport_phase(&mut tapped);
    let ticked = KeysState::on_tick(tapped, &mut running);
    assert!(
        !ticked.tiles[grid_index(4, 4)],
        "a tap still waiting at Stop does not sound at the next Play"
    );
    let press = DeviceInput::GridPress { x: 4, y: 4 };
    let mut held = KeysState::on_input(ticked, press, &mut running);
    KeysState::forget_presses_ahead(&mut held);
    KeysState::reset_transport_phase(&mut held);
    let ticked = KeysState::on_tick(held, &mut running);
    assert_eq!(
        ticked.trigger_types[grid_index(4, 4)],
        TileTriggerType::Stable,
        "nor does one still held, which stays lit"
    );
}
