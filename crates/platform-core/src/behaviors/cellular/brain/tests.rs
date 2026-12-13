use super::*;

#[test]
fn state_machine_cycles_firing_refractory_dead_with_threshold() {
    let mut state =
        BrainState::init(serde_json::json!({ "fireThreshold": 1, "randomSeedCells": 0 })).unwrap();
    state.cells[grid_index(1, 1)] = 1;
    let mut context = BehaviorContext::new();

    let next = BrainState::on_tick(state, &mut context);
    assert_eq!(next.cells[grid_index(0, 0)], 1);
    let next = BrainState::on_tick(next, &mut context);
    assert_eq!(next.cells[grid_index(0, 0)], 2);
    let next = BrainState::on_tick(next, &mut context);
    assert_eq!(next.cells[grid_index(0, 0)], 0);
}

#[test]
fn fire_threshold_prevents_insufficient_neighbors() {
    let mut state =
        BrainState::init(serde_json::json!({ "fireThreshold": 3, "randomSeedCells": 0 })).unwrap();
    state.cells[grid_index(1, 1)] = 1;
    state.cells[grid_index(0, 1)] = 1;

    let next = BrainState::on_tick(state, &mut BehaviorContext::new());
    assert_eq!(next.cells[grid_index(0, 0)], 0);
}

#[test]
fn render_input_and_config_menu_match_legacy_contract() {
    let state = BrainState::init(Value::Null).unwrap();
    let mut context = BehaviorContext::new();
    let toggled = BrainState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert_eq!(toggled.cells[grid_index(2, 3)], 1);
    assert_eq!(
        toggled.trigger_types[grid_index(2, 3)],
        TileTriggerType::Activate
    );
    let toggled =
        BrainState::on_input(toggled, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert_eq!(toggled.cells[grid_index(2, 3)], 0);
    assert_eq!(
        toggled.trigger_types[grid_index(2, 3)],
        TileTriggerType::Deactivate
    );

    let mut state =
        BrainState::init(serde_json::json!({ "fireThreshold": 1, "randomSeedCells": 0 })).unwrap();
    state.cells[grid_index(5, 5)] = 1;
    let next = BrainState::on_tick(state, &mut context);
    let model = BrainState::render_model(&next);
    assert_eq!(model.tiles.len(), TILE_COUNT);
    assert!(model.tiles.iter().any(|cell| *cell));
    assert_eq!(model.trigger_types.as_ref().unwrap().len(), TILE_COUNT);

    let menu = BrainState::config_menu();
    assert_eq!(menu.len(), 5);
    assert_eq!(menu[0].key, "fireThreshold");
    assert_eq!(menu[1].key, "seedInterval");
    assert_eq!(menu[2].key, "spawnStep");
    assert_eq!(menu[3].key, "randomSeedCells");
    assert_eq!(menu[4].key, "seedRandom");
}

#[test]
fn default_run_avoids_consecutive_empty_or_full_frames() {
    let mut state = BrainState::init(Value::Null).unwrap();
    let mut context = BehaviorContext::new();
    let mut empty_run = 0;
    let mut full_run = 0;

    for _ in 0..300 {
        state = BrainState::on_tick(state, &mut context);
        let model = BrainState::render_model(&state);
        empty_run = if model.tiles.iter().all(|cell| !*cell) {
            empty_run + 1
        } else {
            0
        };
        full_run = if model.tiles.iter().all(|cell| *cell) {
            full_run + 1
        } else {
            0
        };
        assert!(empty_run <= 1);
        assert!(full_run <= 1);
    }
}

#[test]
fn malformed_saved_state_normalizes_vectors_parameters_and_counters() {
    let state = BrainState::restore(serde_json::json!({
        "cells": [1, 2, 9, "bad"],
        "triggerTypes": ["activate", "bad"],
        "fireThreshold": -1,
        "randomSeedCells": -1,
        "seedInterval": 999,
        "spawnStep": 999,
        "generation": u64::MAX,
        "tickCounter": u64::MAX
    }))
    .unwrap();

    assert_eq!(state.cells.len(), TILE_COUNT);
    assert_eq!(state.cells[..4], [1, 2, 2, 0]);
    assert_eq!(state.trigger_types.len(), TILE_COUNT);
    assert_eq!(state.trigger_types[0], TileTriggerType::Activate);
    assert_eq!(state.trigger_types[1], TileTriggerType::None);
    assert_eq!(state.fire_threshold, 1);
    assert_eq!(state.random_seed_cells, 0);
    assert_eq!(state.seed_interval, 30);
    assert_eq!(state.spawn_step, 63);
    assert_eq!(state.generation, 0);
    assert_eq!(state.tick_counter, 0);

    let next = BrainState::on_tick(state, &mut BehaviorContext::new());
    assert_eq!(next.cells.len(), TILE_COUNT);
    assert_eq!(next.trigger_types.len(), TILE_COUNT);
}

#[test]
fn manual_seeding_uses_the_spawn_count_and_scheduled_seeding_adds_the_fire_threshold() {
    let mut context = BehaviorContext::new();
    let state = BrainState::init(serde_json::json!({
        "cells": [],
        "randomSeedCells": 4,
        "seedInterval": 0
    }))
    .unwrap();
    let seeded = BrainState::on_input(
        state,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "seedRandom".into(),
        }),
        &mut context,
    );
    assert_eq!(seeded.cells.iter().filter(|cell| **cell == 1).count(), 4);

    let zero = BrainState::init(serde_json::json!({
        "cells": [],
        "randomSeedCells": 0
    }))
    .unwrap();
    let zero = BrainState::on_input(
        zero.clone(),
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "seedRandom".into(),
        }),
        &mut context,
    );
    assert_eq!(
        zero,
        BrainState::init(serde_json::json!({
            "cells": [],
            "randomSeedCells": 0
        }))
        .unwrap()
    );

    let scheduled = BrainState::init(serde_json::json!({
        "cells": [],
        "randomSeedCells": 20,
        "seedInterval": 1,
        "spawnStep": 0
    }))
    .unwrap();
    let scheduled = BrainState::on_tick(scheduled, &mut context);
    assert_eq!(
        scheduled.cells.iter().filter(|cell| **cell == 1).count(),
        20 + scheduled.fire_threshold - 1
    );
}

#[test]
fn a_scheduled_clump_at_the_corner_stays_whole() {
    let mut cells = vec![0; TILE_COUNT];
    let mut triggers = vec![TileTriggerType::None; TILE_COUNT];
    seed_scheduled_cells(&mut cells, &mut triggers, 5, TILE_COUNT - 1);
    let lit = (0..TILE_COUNT)
        .filter(|index| cells[*index] == 1)
        .collect::<Vec<_>>();
    assert_eq!(lit.len(), 5);
    let xs = lit
        .iter()
        .map(|index| index % GRID_WIDTH)
        .collect::<Vec<_>>();
    let ys = lit
        .iter()
        .map(|index| index / GRID_WIDTH)
        .collect::<Vec<_>>();
    assert!(xs.iter().max().unwrap() - xs.iter().min().unwrap() < 3);
    assert!(ys.iter().max().unwrap() - ys.iter().min().unwrap() < 2);
}

#[test]
fn a_press_on_a_dark_resting_tile_fires_it() {
    let mut context = BehaviorContext::new();
    let mut state =
        BrainState::init(serde_json::json!({ "randomSeedCells": 0, "cells": [] })).unwrap();
    state.cells[grid_index(4, 4)] = 2;
    assert!(!BrainState::render_model(&state).tiles[grid_index(4, 4)]);
    let pressed = BrainState::on_input(state, DeviceInput::GridPress { x: 4, y: 4 }, &mut context);
    assert_eq!(pressed.cells[grid_index(4, 4)], 1);
    assert!(BrainState::render_model(&pressed).tiles[grid_index(4, 4)]);
    assert_eq!(
        pressed.trigger_types[grid_index(4, 4)],
        TileTriggerType::Activate
    );
}

fn seeded_brain(seed: u64) -> Vec<Vec<u8>> {
    crate::behavior_random::LayerRandom::new(Some(seed)).scope(|| {
        let mut c = BehaviorContext::new();
        let mut s = BrainState::init(serde_json::json!({ "seedInterval": 4 })).unwrap();
        (0..16)
            .map(|_| {
                s = BrainState::on_tick(s.clone(), &mut c);
                s.cells.clone()
            })
            .collect()
    })
}

#[test]
fn scheduled_clumps_follow_the_seed() {
    assert_eq!(seeded_brain(2), seeded_brain(2));
    assert_ne!(seeded_brain(2), seeded_brain(3));
}
