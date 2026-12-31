use super::*;

#[test]
fn empty_config_seeds_quiet_default_oscillator_but_deserialized_empty_stays_empty() {
    let state = LifeState::init(serde_json::json!({})).unwrap();
    assert_eq!(state.cells.iter().filter(|cell| **cell).count(), 3);
    assert!(!state.cells[grid_index(2, 3)]);
    assert!(!state.trigger_types.contains(&TileTriggerType::Activate));
    let restored = LifeState::restore(serde_json::json!({
        "width": GRID_WIDTH,
        "height": GRID_HEIGHT,
        "cells": [],
        "randomCellsPerTick": 0,
        "randomTickInterval": 1,
        "gliderSpawnInterval": 0,
        "spawnStep": 0,
        "triggerTypes": []
    }))
    .unwrap();
    assert!(restored.cells.iter().all(|cell| !cell));
}

#[test]
fn default_seed_does_not_become_terminal_static_over_detector_window() {
    let mut context = BehaviorContext::new();
    let mut state = LifeState::init(serde_json::json!({})).unwrap();
    let mut static_frames = 0;
    for _ in 0..300 {
        let previous = state.cells.clone();
        state = LifeState::on_tick(state, &mut context);
        if state.cells == previous {
            static_frames += 1;
        } else {
            static_frames = 0;
        }
        assert!(static_frames <= 2);
    }
}

#[test]
fn blinker_oscillates() {
    let mut state = LifeState::init(serde_json::json!({ "cells": [] })).unwrap();
    state.cells[grid_index(2, 3)] = true;
    state.cells[grid_index(3, 3)] = true;
    state.cells[grid_index(4, 3)] = true;
    let mut context = BehaviorContext::new();
    let next = LifeState::on_tick(state, &mut context);
    assert!(next.cells[grid_index(3, 2)]);
    assert!(next.cells[grid_index(3, 3)]);
    assert!(next.cells[grid_index(3, 4)]);
    assert!(!next.cells[grid_index(2, 3)]);
}

#[test]
fn twelve_cells_in_blocks_stay_put() {
    let mut state = LifeState::init(serde_json::json!({ "cells": [] })).unwrap();
    for (x, y) in [
        (1, 1),
        (2, 1),
        (1, 2),
        (2, 2),
        (5, 1),
        (6, 1),
        (5, 2),
        (6, 2),
        (1, 5),
        (2, 5),
        (1, 6),
        (2, 6),
    ] {
        state.cells[grid_index(x, y)] = true;
    }
    let mut context = BehaviorContext::new();

    let next = LifeState::on_tick(state, &mut context);

    assert_eq!(next.cells.iter().filter(|cell| **cell).count(), 12);
}

#[test]
fn block_is_stable_and_grid_press_toggles_the_tiles_cell() {
    let mut state = LifeState::init(serde_json::json!({ "cells": [] })).unwrap();
    for (x, y) in [(2, 2), (3, 2), (2, 3), (3, 3)] {
        state.cells[grid_index(x, y)] = true;
    }
    let next = LifeState::on_tick(state.clone(), &mut BehaviorContext::new());
    assert_eq!(next.cells, state.cells);
    assert_eq!(
        next.trigger_types[grid_index(2, 2)],
        TileTriggerType::Stable
    );

    let mut context = BehaviorContext::new();
    let toggled = LifeState::on_input(
        LifeState::init(serde_json::json!({ "cells": [] })).unwrap(),
        DeviceInput::GridPress { x: 2, y: 3 },
        &mut context,
    );
    assert!(toggled.cells[grid_index(2, 3)]);
    let toggled = LifeState::on_input(toggled, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert!(!toggled.cells[grid_index(2, 3)]);
}

#[test]
fn render_config_and_serialization_match_contract() {
    let mut state = LifeState::init(serde_json::json!({ "cells": [] })).unwrap();
    state.cells[grid_index(1, 1)] = true;
    let model = LifeState::render_model(&state);
    assert_eq!(model.trigger_types.as_ref().unwrap().len(), TILE_COUNT);

    let menu = LifeState::config_menu();
    assert_eq!(
        menu.iter()
            .map(|item| item.key.as_str())
            .collect::<Vec<_>>(),
        vec![
            "randomTickInterval",
            "spawnStep",
            "randomCellsPerTick",
            "gliderSpawnInterval",
            "spawnRandom",
            "spawnGlider",
            "clearGrid"
        ]
    );

    let raw = LifeState::save(&state).unwrap();
    assert_eq!(LifeState::restore(raw).unwrap(), state);
}

#[test]
fn spawn_glider_action_adds_a_glider_in_a_random_corner_of_the_seed() {
    let glider = |seed| {
        crate::behavior_random::LayerRandom::new(Some(seed)).scope(|| {
            LifeState::on_input(
                LifeState::init(serde_json::json!({ "cells": [] })).unwrap(),
                DeviceInput::BehaviorAction(BehaviorActionInput {
                    action_type: "spawnGlider".into(),
                }),
                &mut BehaviorContext::new(),
            )
        })
    };
    let mut corners = std::collections::HashSet::new();
    for seed in 0..48 {
        let state = glider(seed);
        assert_eq!(state, glider(seed));
        let lit = (0..TILE_COUNT)
            .filter(|i| state.cells[*i])
            .collect::<Vec<_>>();
        assert_eq!(lit.len(), 5);
        assert!(lit
            .iter()
            .all(|i| state.trigger_types[*i] == TileTriggerType::Activate));
        corners.insert((lit[0] % GRID_WIDTH < 4, lit[0] / GRID_WIDTH < 4));
    }
    assert_eq!(corners.len(), 4);
}

#[test]
fn spawn_random_action_and_random_tick_spawn_activate_cells() {
    let mut context = BehaviorContext::new();
    let empty = LifeState::init(serde_json::json!({
        "cells": [],
        "randomCellsPerTick": 4
    }))
    .unwrap();
    let spawned = LifeState::on_input(
        empty.clone(),
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "spawnRandom".into(),
        }),
        &mut context,
    );
    assert_eq!(spawned.cells.iter().filter(|cell| **cell).count(), 4);
    assert!(spawned.trigger_types.contains(&TileTriggerType::Activate));

    let random_tick = LifeState::init(serde_json::json!({
        "cells": [],
        "randomCellsPerTick": 4,
        "randomTickInterval": 1,
        "spawnStep": 0
    }))
    .unwrap();
    let ticked = LifeState::on_tick(random_tick, &mut context);
    assert_eq!(ticked.cells.iter().filter(|cell| **cell).count(), 4);
    assert!(ticked.trigger_types.contains(&TileTriggerType::Activate));

    let zero = LifeState::init(serde_json::json!({
        "cells": [],
        "randomCellsPerTick": 0
    }))
    .unwrap();
    let zero = LifeState::on_input(
        zero,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "spawnRandom".into(),
        }),
        &mut context,
    );
    assert_eq!(
        zero.cells.iter().filter(|cell| **cell).count(),
        SPAWN_RANDOM_AT_COUNT_0
    );
    assert_eq!(
        zero.trigger_types
            .iter()
            .filter(|trigger| **trigger == TileTriggerType::Activate)
            .count(),
        SPAWN_RANDOM_AT_COUNT_0
    );

    let ignored = LifeState::on_input(
        spawned.clone(),
        DeviceInput::GridPress { x: 99, y: 0 },
        &mut context,
    );
    assert_eq!(ignored, spawned);
}

#[test]
fn glider_interval_is_disabled_by_default_and_spawn_step_delays_it() {
    let mut context = BehaviorContext::new();
    let default_state = LifeState::init(serde_json::json!({ "cells": [] })).unwrap();
    let default_next = LifeState::on_tick(default_state, &mut context);
    assert!(default_next.cells.iter().all(|cell| !cell));

    let delayed = LifeState::init(serde_json::json!({
        "cells": [],
        "gliderSpawnInterval": 2,
        "spawnStep": 1
    }))
    .unwrap();
    let first = LifeState::on_tick(delayed, &mut context);
    assert!(first.cells.iter().all(|cell| !cell));

    let second = LifeState::on_tick(first, &mut context);
    assert_eq!(second.cells.iter().filter(|cell| **cell).count(), 5);
    let corner = [(false, false), (true, false), (false, true), (true, true)]
        .into_iter()
        .find(|(flip_x, flip_y)| {
            let mut glider = vec![false; TILE_COUNT];
            seed_glider(&mut glider, (*flip_x, *flip_y));
            glider == second.cells
        });
    assert!(corner.is_some());
    for (index, alive) in second.cells.iter().enumerate() {
        if *alive {
            assert_eq!(second.trigger_types[index], TileTriggerType::Activate);
        }
    }
}

#[test]
fn automatic_gliders_fly_in_from_every_corner() {
    crate::behavior_random::LayerRandom::new(Some(3)).scope(|| {
        let mut context = BehaviorContext::new();
        let mut corners = Vec::new();
        for _ in 0..32 {
            let empty =
                LifeState::init(serde_json::json!({ "cells": [], "gliderSpawnInterval": 1 }))
                    .unwrap();
            let next = LifeState::on_tick(empty, &mut context);
            let corner = [(false, false), (true, false), (false, true), (true, true)]
                .into_iter()
                .find(|(flip_x, flip_y)| {
                    let mut glider = vec![false; TILE_COUNT];
                    seed_glider(&mut glider, (*flip_x, *flip_y));
                    glider == next.cells
                })
                .unwrap();
            if !corners.contains(&corner) {
                corners.push(corner);
            }
        }
        assert_eq!(corners.len(), 4);
    });
}

#[test]
fn glider_moves_diagonally_after_four_generations() {
    let mut state = LifeState::init(serde_json::json!({ "cells": [] })).unwrap();
    for (x, y) in [(2, 1), (3, 2), (1, 3), (2, 3), (3, 3)] {
        state.cells[grid_index(x, y)] = true;
    }
    let mut context = BehaviorContext::new();
    for _ in 0..4 {
        state = LifeState::on_tick(state, &mut context);
    }
    for (x, y) in [(3, 2), (4, 3), (2, 4), (3, 4), (4, 4)] {
        assert!(state.cells[grid_index(x, y)]);
    }
}

#[test]
fn malformed_saved_state_normalizes_without_tick_panics() {
    let state = LifeState::restore(serde_json::json!({
        "width": 999,
        "height": 1,
        "cells": [true, "bad"],
        "triggerTypes": ["activate", "bad"],
        "randomCellsPerTick": 999,
        "randomTickInterval": -4,
        "gliderSpawnInterval": 999,
        "spawnStep": -4,
        "generation": u64::MAX,
        "tickCounter": u64::MAX
    }))
    .unwrap();

    assert_eq!(state.width, GRID_WIDTH);
    assert_eq!(state.height, GRID_HEIGHT);
    assert_eq!(state.cells.len(), TILE_COUNT);
    assert!(state.cells[0]);
    assert_eq!(state.trigger_types.len(), TILE_COUNT);
    assert_eq!(state.trigger_types[0], TileTriggerType::Activate);
    assert_eq!(state.trigger_types[1], TileTriggerType::None);
    assert_eq!(state.random_cells_per_tick, 20);
    assert_eq!(state.random_tick_interval, 0);
    assert_eq!(state.glider_spawn_interval, 20);
    assert_eq!(state.spawn_step, 0);
    assert_eq!(state.generation, 0);
    assert_eq!(state.tick_counter, 0);

    let next = LifeState::on_tick(state, &mut BehaviorContext::new());
    assert_eq!(next.cells.len(), TILE_COUNT);
    assert_eq!(next.trigger_types.len(), TILE_COUNT);
}

#[test]
fn missing_saved_state_seeds_defaults_but_empty_state_does_not() {
    let missing = LifeState::restore(serde_json::json!({})).unwrap();
    assert_eq!(missing.cells.iter().filter(|cell| **cell).count(), 3);

    let empty = LifeState::restore(serde_json::json!({ "cells": [] })).unwrap();
    assert!(empty.cells.iter().all(|cell| !*cell));
}
