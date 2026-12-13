use super::*;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}
fn base() -> GravityState {
    GravityState::init(serde_json::json!({"spawnRatePct":0,"slideChancePct":100,"settleAge":8}))
        .unwrap()
}
fn visible(state: &GravityState) -> Vec<bool> {
    GravityState::render_model(state).tiles
}

#[test]
fn menu_palette_normalize_and_serialization() {
    let menu = GravityState::config_menu();
    assert_eq!(menu[0].key, "spawnRatePct");
    assert_eq!(menu[0].max, Some(100));
    assert_eq!(menu[1].key, "slideChancePct");
    assert_eq!(menu[2].key, "settleAge");
    assert_eq!(menu[2].max, Some(32));
    assert_eq!(menu[3].key, "gravityDir");
    assert_eq!(menu[4].key, "dropSand");
    assert_eq!(menu[5].key, "clearBottom");
    assert_eq!(menu[6].key, "invertGravity");
    let state = GravityState::restore(serde_json::json!({"tiles":[9,0],"age":[999],"gravityDir":"bad","tickCounter":5,"spawnRatePct":999,"slideChancePct":999,"settleAge":99,"triggerTypes":["activate"]})).unwrap();
    assert_eq!(state.tiles[0], SAND);
    assert_eq!(state.age[0], u8::MAX);
    assert_eq!(state.gravity_dir, "down");
    assert_eq!(state.spawn_rate_pct, 100);
    assert_eq!(state.settle_age, 32);
    assert!(!state.trigger_types.contains(&TileTriggerType::Activate));
    assert_eq!(state.tick_counter, 0);
    let serialized = GravityState::save(&state).unwrap();
    assert!(serialized.get("triggerTypes").is_none());
    assert!(serialized.get("tickCounter").is_none());
    assert_eq!(
        GravityState::save(&GravityState::restore(serialized.clone()).unwrap()).unwrap(),
        serialized
    );
    let model = GravityState::render_model(&state);
    assert_eq!(model.palette.inactive, crate::palette::BLACK);
    assert_eq!(model.palette.active, [255, 220, 120]);
}

#[test]
fn duplicate_destinations_are_prevented_and_spawn_does_not_mask_vacated_origin() {
    let mut context = context();
    let mut state = base();
    state.tiles[grid_index(0, 2)] = SAND;
    state.tiles[grid_index(2, 2)] = SAND;
    state.tiles[grid_index(0, 1)] = SAND;
    state.tiles[grid_index(2, 1)] = SAND;
    state.tiles[grid_index(3, 1)] = SAND;
    state.tiles[grid_index(0, 0)] = SAND;
    state.tiles[grid_index(1, 0)] = SAND;
    state.tiles[grid_index(2, 0)] = SAND;
    state.tiles[grid_index(3, 0)] = SAND;

    let ticked = GravityState::on_tick(state, &mut context);

    assert_eq!(ticked.tiles[grid_index(1, 1)], SAND);
    assert_eq!(ticked.tiles[grid_index(0, 2)], SAND);

    let mut state = GravityState::init(serde_json::json!({ "spawnRatePct": 100 })).unwrap();
    state.tiles[grid_index(4, 7)] = SAND;
    let ticked = GravityState::on_tick(state, &mut context);
    assert_eq!(ticked.tiles[grid_index(4, 7)], EMPTY);
    assert_eq!(
        ticked.trigger_types[grid_index(4, 7)],
        TileTriggerType::Deactivate
    );
}

#[test]
fn grid_press_and_fall_non_wrapping_one_step() {
    let mut context = context();
    let state = base();
    let state = GravityState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert_eq!(state.tiles[grid_index(2, 3)], SAND);
    assert_eq!(
        state.trigger_types[grid_index(2, 3)],
        TileTriggerType::Activate
    );
    let ticked = GravityState::on_tick(state, &mut context);
    assert_eq!(ticked.tiles[grid_index(2, 2)], SAND);
    assert_eq!(ticked.tiles[grid_index(2, 1)], EMPTY);
    assert_eq!(
        ticked.trigger_types[grid_index(2, 2)],
        TileTriggerType::Activate
    );
    assert_eq!(
        ticked.trigger_types[grid_index(2, 3)],
        TileTriggerType::Deactivate
    );
}

#[test]
fn direction_edges_and_one_step_motion_do_not_wrap() {
    let mut context = context();
    let cases = [
        ("down", (3, GRID_HEIGHT - 1), (3, 0), (3, 4), (3, 3)),
        ("left", (GRID_WIDTH - 1, 3), (0, 3), (4, 3), (3, 3)),
        ("up", (3, 0), (3, GRID_HEIGHT - 1), (3, 3), (3, 4)),
        ("right", (0, 3), (GRID_WIDTH - 1, 3), (3, 3), (4, 3)),
    ];

    for (dir, source, dest, origin, moved) in cases {
        let state = GravityState::init(serde_json::json!({
            "gravityDir": dir,
            "spawnRatePct": 0,
            "slideChancePct": 0,
            "settleAge": 8
        }))
        .unwrap();
        let dropped = GravityState::on_input(
            state,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "dropSand".into(),
            }),
            &mut context,
        );
        assert_eq!(dropped.tiles[grid_index(source.0, source.1)], SAND, "{dir}");

        let cleared = GravityState::on_input(
            dropped,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "clearBottom".into(),
            }),
            &mut context,
        );
        assert_eq!(cleared.tiles[grid_index(dest.0, dest.1)], EMPTY, "{dir}");

        let mut state = GravityState::init(serde_json::json!({
            "gravityDir": dir,
            "spawnRatePct": 0,
            "slideChancePct": 0
        }))
        .unwrap();
        state.tiles[grid_index(origin.0, origin.1)] = SAND;
        let ticked = GravityState::on_tick(state, &mut context);
        assert_eq!(ticked.tiles[grid_index(origin.0, origin.1)], EMPTY, "{dir}");
        assert_eq!(ticked.tiles[grid_index(moved.0, moved.1)], SAND, "{dir}");
        assert_eq!(ticked.tiles[grid_index(dest.0, dest.1)], EMPTY, "{dir}");
    }
}

#[test]
fn short_legacy_payload_normalizes_and_round_trips() {
    let state = GravityState::restore(serde_json::json!({
        "tiles": [1, 0, 7],
        "age": [999],
        "gravityDir": "right",
        "spawnRatePct": 101,
        "slideChancePct": 101,
        "settleAge": 0
    }))
    .unwrap();

    assert_eq!(state.tiles.len(), TILE_COUNT);
    assert_eq!(state.age.len(), TILE_COUNT);
    assert_eq!(state.tiles[0], SAND);
    assert_eq!(state.tiles[2], SAND);
    assert_eq!(state.age[0], u8::MAX);
    assert_eq!(state.age[2], 0);
    assert_eq!(state.gravity_dir, "right");
    assert_eq!(state.settle_age, 1);
    assert_eq!(state.spawn_rate_pct, 100);
    assert_eq!(state.slide_chance_pct, 100);

    let serialized = GravityState::save(&state).unwrap();
    assert_eq!(
        GravityState::save(&GravityState::restore(serialized.clone()).unwrap()).unwrap(),
        serialized
    );
}

#[test]
fn slide_clear_bottom_invert_and_spawn_are_deterministic() {
    let mut context = context();
    let mut state = base();
    state.tiles[grid_index(2, 2)] = SAND;
    state.tiles[grid_index(2, 1)] = SAND;
    state.tiles[grid_index(1, 0)] = SAND;
    state.tiles[grid_index(2, 0)] = SAND;
    state.tiles[grid_index(3, 0)] = SAND;
    let slid = GravityState::on_tick(state, &mut context);
    assert!(slid.tiles[grid_index(1, 1)] == SAND || slid.tiles[grid_index(3, 1)] == SAND);
    let inverted = GravityState::on_input(
        slid,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "invertGravity".into(),
        }),
        &mut context,
    );
    assert_eq!(inverted.gravity_dir, "up");
    assert!(!inverted.trigger_types.contains(&TileTriggerType::Activate));
    let flipped_back = GravityState::on_input(
        inverted.clone(),
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "invertGravity".into(),
        }),
        &mut context,
    );
    assert_eq!(flipped_back.gravity_dir, "down");
    let mut sideways = inverted.clone();
    sideways.gravity_dir = "left".into();
    let sideways = GravityState::on_input(
        sideways,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "invertGravity".into(),
        }),
        &mut context,
    );
    assert_eq!(sideways.gravity_dir, "right");
    let mut cleared = inverted;
    cleared.tiles[grid_index(4, 7)] = SAND;
    let cleared = GravityState::on_input(
        cleared,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "clearBottom".into(),
        }),
        &mut context,
    );
    assert_eq!(cleared.tiles[grid_index(4, 7)], EMPTY);
    assert_eq!(
        cleared.trigger_types[grid_index(4, 7)],
        TileTriggerType::Deactivate
    );
    let dropped = GravityState::on_input(
        base(),
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "dropSand".into(),
        }),
        &mut context,
    );
    assert_eq!(
        dropped.tiles.iter().filter(|c| **c == SAND).count(),
        GRID_WIDTH
    );
}

#[test]
fn default_self_sustains_and_leak_is_bounded() {
    let mut context = context();
    let mut state = GravityState::init(serde_json::Value::Null).unwrap();
    let mut previous = visible(&state);
    let mut terminal_same = 1usize;
    let mut terminal_full = usize::from(previous.iter().all(|tile| *tile));
    let mut final_frames = Vec::new();
    for _ in 0..300 {
        state = GravityState::on_tick(state, &mut context);
        let frame = visible(&state);
        terminal_same = if frame == previous {
            terminal_same + 1
        } else {
            1
        };
        terminal_full = if frame.iter().all(|tile| *tile) {
            terminal_full + 1
        } else {
            0
        };
        assert!(
            state
                .trigger_types
                .iter()
                .filter(|trigger| **trigger == TileTriggerType::Deactivate)
                .count()
                <= TILE_COUNT / 2
        );
        final_frames.push(frame.clone());
        if final_frames.len() > 16 {
            final_frames.remove(0);
        }
        previous = frame;
    }
    assert!(terminal_same <= 2);
    assert!(terminal_full <= 2);
    assert!(final_frames.windows(2).any(|window| window[0] != window[1]));
}
