use super::*;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn movement_uses_eighth_tile_units_and_clamps_walls() {
    let mut state = BubblesState::init(
        serde_json::json!({ "spawnInterval": 0, "drift": 0, "current": 8, "buoyancy": 2 }),
    )
    .unwrap();
    state.bubbles.push(Bubble {
        x: 6 * SUBSTEPS,
        y: 0,
        radius: 1,
    });
    let ticked = BubblesState::on_tick(state, &mut context());
    assert_eq!(ticked.bubbles[0].x, 7 * SUBSTEPS);
    assert_eq!(ticked.bubbles[0].y, 16);
}

#[test]
fn spawn_interval_count_and_cap_are_respected() {
    let mut state = BubblesState::init(
        serde_json::json!({ "spawnInterval": 2, "spawnCount": 3, "maxBubbles": 5 }),
    )
    .unwrap();
    state = BubblesState::on_tick(state, &mut context());
    assert!(state.bubbles.len() <= 3 && !state.bubbles.is_empty());
    state = BubblesState::on_tick(state, &mut context());
    let after_off_step = state.bubbles.len();
    state = BubblesState::on_tick(state, &mut context());
    assert!(state.bubbles.len() <= after_off_step + 3);
    assert!(state.bubbles.len() <= 5);
}

#[test]
fn defaults_float_upward_and_spawn_visibly_within_cap() {
    let mut state = BubblesState::init(serde_json::json!({})).unwrap();
    state.spawn_interval = 0;
    state.bubbles.push(Bubble {
        x: 4 * SUBSTEPS,
        y: 0,
        radius: 1,
    });
    let start = state.bubbles[0].clone();
    state = BubblesState::on_tick(state, &mut context());
    let moved = state
        .bubbles
        .iter()
        .find(|bubble| bubble.x == start.x)
        .unwrap();
    assert!(moved.y - start.y > (moved.x - start.x).abs());

    state = BubblesState::init(serde_json::json!({})).unwrap();
    let cap = state.max_bubbles;
    for _ in 0..12 {
        state = BubblesState::on_tick(state, &mut context());
    }
    assert!(!state.bubbles.is_empty());
    assert!(state.bubbles.len() <= cap);
}

#[test]
fn render_shapes_match_size_levels() {
    assert_eq!(
        bubble_tiles(&Bubble {
            x: SUBSTEPS,
            y: SUBSTEPS,
            radius: 1
        }),
        vec![(1, 1)]
    );
    let plus = bubble_tiles(&Bubble {
        x: SUBSTEPS,
        y: SUBSTEPS,
        radius: 2,
    });
    assert!(plus.contains(&(1, 1)) && plus.contains(&(0, 1)) && plus.contains(&(1, 2)));
    let hollow = bubble_tiles(&Bubble {
        x: SUBSTEPS,
        y: SUBSTEPS,
        radius: 3,
    });
    assert!(!hollow.contains(&(1, 1)) && hollow.contains(&(0, 1)) && hollow.contains(&(2, 1)));
    assert!(!hollow.contains(&(0, 0)) && !hollow.contains(&(2, 2)));
}

#[test]
fn input_spawns_render_immediately_and_deserialize_is_bounded() {
    let state = BubblesState::init(serde_json::json!({ "spawnInterval": 0, "drift": 0 })).unwrap();
    let input =
        BubblesState::on_input(state, DeviceInput::GridPress { x: 2, y: 0 }, &mut context());
    assert!(input.tiles[grid_index(2, 0)]);
    assert_eq!(
        input.trigger_types[grid_index(2, 0)],
        TileTriggerType::Activate
    );

    let oversized = serde_json::json!({
        "bubbles": (0..80)
            .map(|index| serde_json::json!({ "x": index * SUBSTEPS, "y": 0, "radius": 9 }))
            .collect::<Vec<_>>(),
        "tiles": [true],
        "triggerTypes": [],
        "minRadius": 1,
        "maxRadius": 4,
        "spawnInterval": 0,
        "spawnStep": 99,
        "spawnCount": 20,
        "drift": 99,
        "current": -99,
        "buoyancy": 0,
        "maxBubbles": 8,
        "tickCounter": 123
    });
    let restored = BubblesState::restore(oversized).unwrap();
    assert_eq!(restored.bubbles.len(), 8);
    assert_eq!(restored.tiles.len(), TILE_COUNT);
    assert_eq!(restored.trigger_types.len(), TILE_COUNT);
    assert!(restored.bubbles.iter().all(|bubble| bubble.radius <= 4));
}

#[test]
fn merge_repeats_in_stable_order_and_despawns_above_top() {
    let mut state = BubblesState::init(
        serde_json::json!({ "spawnInterval": 0, "drift": 0, "buoyancy": 1, "maxRadius": 4 }),
    )
    .unwrap();
    state.bubbles = vec![
        Bubble {
            x: 0,
            y: 0,
            radius: 1,
        },
        Bubble {
            x: SUBSTEPS,
            y: 0,
            radius: 1,
        },
        Bubble {
            x: 2 * SUBSTEPS,
            y: 0,
            radius: 1,
        },
    ];
    let ticked = BubblesState::on_tick(state, &mut context());
    assert_eq!(ticked.bubbles.len(), 1);
    assert_eq!(ticked.bubbles[0].radius, 3);

    let mut top =
        BubblesState::init(serde_json::json!({ "spawnInterval": 0, "drift": 0, "buoyancy": 8 }))
            .unwrap();
    top.bubbles.push(Bubble {
        x: 0,
        y: (GRID_HEIGHT as i32 + 2) * SUBSTEPS,
        radius: 1,
    });
    assert!(BubblesState::on_tick(top, &mut context())
        .bubbles
        .is_empty());
}

#[test]
fn config_menu_normalization_serialization_and_render_contract() {
    let state = BubblesState::init(
        serde_json::json!({ "minRadius": 9, "maxRadius": 1, "current": 99, "buoyancy": 0 }),
    )
    .unwrap();
    assert_eq!(
        (
            state.min_radius,
            state.max_radius,
            state.current,
            state.buoyancy
        ),
        (4, 1, 8, 1)
    );
    assert_eq!(super::radius_range(&state), (1, 4));
    assert_eq!(BubblesState::config_menu().last().unwrap().key, "addBubble");
    let serialized = BubblesState::save(&state).unwrap();
    assert!(serialized.get("tickCounter").is_none());
}

#[test]
fn a_press_at_max_bubbles_moves_the_nearest_bubble() {
    let s = BubblesState::init(serde_json::json!({ "maxBubbles": 1, "spawnInterval": 0 })).unwrap();
    let s = BubblesState::on_input(s, DeviceInput::GridPress { x: 1, y: 1 }, &mut context());
    let s = BubblesState::on_input(s, DeviceInput::GridPress { x: 6, y: 4 }, &mut context());
    assert_eq!(s.bubbles.len(), 1);
    assert_eq!(
        (s.bubbles[0].x, s.bubbles[0].y),
        (6 * SUBSTEPS, 4 * SUBSTEPS)
    );
    assert!(s.tiles[grid_index(6, 4)]);
    assert_eq!(s.trigger_types[grid_index(6, 4)], TileTriggerType::Activate);
    assert_eq!(
        s.trigger_types[grid_index(1, 1)],
        TileTriggerType::Deactivate
    );
}

#[test]
fn a_larger_bubble_plays_louder() {
    let state = BubblesState::restore(serde_json::json!({
        "minRadius": 1, "maxRadius": 4,
        "bubbles": [{ "x": 64, "y": 64, "radius": 1 }, { "x": 320, "y": 320, "radius": 4 }],
    }))
    .unwrap();
    let model = BubblesState::render_model(&state);
    assert_eq!([1, 3].map(|at| model.tile_intensity(at, at)), [63, 118]);
}
