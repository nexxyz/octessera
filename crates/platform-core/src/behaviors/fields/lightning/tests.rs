use super::*;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}
fn base(edge: &str) -> LightningState {
    LightningState::init(serde_json::json!({"branchChancePct":0,"jitterChancePct":0,"decayTicks":2,"leaderLimit":3,"targetEdge":edge})).unwrap()
}

#[test]
fn menu_palette_and_normalization_contract() {
    let menu = LightningState::config_menu();
    assert_eq!(menu[0].key, "branchChancePct");
    assert_eq!(menu[0].max, Some(100));
    assert_eq!(menu[1].key, "jitterChancePct");
    assert_eq!(menu[2].key, "decayTicks");
    assert_eq!(menu[2].max, Some(16));
    assert_eq!(menu[3].key, "leaderLimit");
    assert_eq!(
        menu[4].options.as_ref().unwrap(),
        &vec!["north", "east", "south", "west"]
    );
    assert_eq!(menu[5].key, "strikeNow");
    let state = LightningState::restore(serde_json::json!({"tiles":[9,1],"ages":[999],"leaders":[{"x":99,"y":0}],"branchChancePct":999,"jitterChancePct":999,"decayTicks":99,"leaderLimit":99,"targetEdge":"bad"})).unwrap();
    assert_eq!(state.tiles[0], TRAIL);
    assert_eq!(state.target_edge, "south");
    assert_eq!(state.decay_ticks, 16);
    assert_eq!(state.leader_limit, 8);
    assert!(!state.trigger_types.contains(&TileTriggerType::Activate));
    let model = LightningState::render_model(&state);
    assert_eq!(model.palette.inactive, crate::palette::BLACK);
    assert_eq!(model.palette.active, [255, 255, 180]);

    let restored_orphan = LightningState::restore(serde_json::json!({
        "tiles":[1],
        "leaders":[],
        "targetEdge":"south"
    }))
    .unwrap();
    assert_eq!(restored_orphan.leaders, vec![LeaderPos { x: 0, y: 0 }]);
}

#[test]
fn target_edges_seed_opposite_and_move_without_cascade() {
    let mut context = context();
    let south = base("south");
    assert!(south.leaders.iter().all(|p| p.y == GRID_HEIGHT - 1));
    let north = base("north");
    assert!(north.leaders.iter().all(|p| p.y == 0));
    let east = base("east");
    assert!(east.leaders.iter().all(|p| p.x == 0));
    let west = base("west");
    assert!(west.leaders.iter().all(|p| p.x == GRID_WIDTH - 1));
    let mut state = base("south");
    clear(&mut state);
    add_leader(&mut state, 3, 6);
    let ticked = LightningState::on_tick(state, &mut context);
    assert!(ticked.tiles[grid_index(3, 5)] != EMPTY);
    assert_eq!(ticked.tiles[grid_index(3, 4)], EMPTY);
}

#[test]
fn flash_reactivates_then_stable_then_clear_deactivate_and_restart() {
    let mut context = context();
    let mut state = base("south");
    clear(&mut state);
    add_leader(&mut state, 2, 1);
    add_leader(&mut state, 2, 2);
    let flashed = LightningState::on_tick(state, &mut context);
    assert_eq!(flashed.tiles[grid_index(2, 1)], FLASH);
    assert_eq!(
        flashed.trigger_types[grid_index(2, 2)],
        TileTriggerType::Activate
    );
    let stable = LightningState::on_tick(flashed, &mut context);
    assert_eq!(
        stable.trigger_types[grid_index(2, 1)],
        TileTriggerType::Stable
    );
    let restarted = LightningState::on_tick(stable, &mut context);
    assert_eq!(
        restarted.trigger_types[grid_index(2, 1)],
        TileTriggerType::Deactivate
    );
    assert!(!restarted.leaders.is_empty());
}

#[test]
fn grid_press_strike_now_and_serialization_are_stable() {
    let mut context = context();
    let state = base("east");
    let pressed =
        LightningState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert_eq!(pressed.leaders, vec![LeaderPos { x: 2, y: 3 }]);
    assert_eq!(
        pressed.trigger_types[grid_index(2, 3)],
        TileTriggerType::Activate
    );
    let struck = LightningState::on_input(
        pressed,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "strikeNow".into(),
        }),
        &mut context,
    );
    assert_eq!(struck.leaders.len(), 1);
    assert_eq!(struck.leaders[0].x, 0);
    let serialized = LightningState::save(&struck).unwrap();
    assert!(serialized.get("triggerTypes").is_none());
    let restored = LightningState::restore(serialized.clone()).unwrap();
    assert_eq!(LightningState::save(&restored).unwrap(), serialized);
}

#[test]
fn a_trail_left_without_a_leader_clears_for_a_new_strike() {
    let mut tiles = vec![EMPTY; TILE_COUNT];
    tiles[grid_index(2, 2)] = TRAIL;
    tiles[grid_index(2, 3)] = TRAIL;
    let state =
        LightningState::restore(serde_json::json!({ "tiles": tiles, "leaders": [] })).unwrap();
    let ticked = LightningState::on_tick(state, &mut BehaviorContext::new());
    assert!(!ticked.tiles.contains(&TRAIL));
    assert_eq!(ticked.leaders.len(), 1);
}

#[test]
fn the_default_bolt_flashes_as_one_path_from_edge_to_edge() {
    let mut context = BehaviorContext::new();
    let mut state = LightningState::init(serde_json::json!({})).unwrap();
    for _ in 0..GRID_HEIGHT * 2 {
        state = LightningState::on_tick(state, &mut context);
        if state.tiles.contains(&FLASH) {
            break;
        }
    }
    let flashed = (0..GRID_HEIGHT)
        .map(|y| (0..GRID_WIDTH).any(|x| state.tiles[grid_index(x, y)] == FLASH))
        .collect::<Vec<_>>();
    assert!(flashed.iter().all(|row| *row), "{flashed:?}");
}

#[test]
fn a_bolt_that_connects_plays_louder_than_a_leader() {
    let played = [LEADER, FLASH].map(|tile| {
        let state = LightningState::restore(serde_json::json!({ "tiles": [tile] })).unwrap();
        LightningState::render_model(&state).tile_intensity(0, 0)
    });
    assert_eq!(played, [72, 120]);
}
