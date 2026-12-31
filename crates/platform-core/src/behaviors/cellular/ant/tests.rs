use super::*;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;

#[test]
fn empty_config_seeds_deterministic_ant_and_autospawns_are_bounded() {
    let mut context = BehaviorContext::new();
    let mut a = AntState::init(serde_json::json!({})).unwrap();
    assert_eq!(a.ants.len(), 1);
    let mut max_activates = 0;
    for _ in 0..32 {
        a = AntState::on_tick(a, &mut context);
        max_activates = max_activates.max(
            a.trigger_types
                .iter()
                .filter(|trigger| **trigger == TileTriggerType::Activate)
                .count(),
        );
    }
    assert!(max_activates <= 8);
}

#[test]
fn ant_moves_flips_wraps_and_a_press_at_max_ants_replaces_the_oldest() {
    let mut context = BehaviorContext::new();
    let mut state = AntState::init(serde_json::json!({ "maxAnts": 1, "ants": [] })).unwrap();
    state = AntState::on_input(state, DeviceInput::GridPress { x: 0, y: 0 }, &mut context);
    let limited = AntState::on_input(
        state.clone(),
        DeviceInput::GridPress { x: 2, y: 2 },
        &mut context,
    );
    assert_eq!(limited.ants.len(), 1);
    assert_eq!((limited.ants[0].x, limited.ants[0].y), (2, 2));

    let ticked = AntState::on_tick(state, &mut context);
    assert!(ticked.cells[grid_index(0, 0)]);
    assert_eq!(ticked.ants[0].x, 1);
    assert_eq!(ticked.ants[0].y, 0);
    assert_eq!(ticked.ants[0].dir, 1);

    let ticked = AntState::on_tick(
        AntState {
            ants: vec![AntAgent { x: 0, y: 0, dir: 0 }],
            cells: {
                let mut cells = vec![false; TILE_COUNT];
                cells[grid_index(0, 0)] = true;
                cells
            },
            trigger_types: vec![TileTriggerType::None; TILE_COUNT],
            max_ants: 1,
            auto_spawn_interval: 0,
            spawn_step: 0,
            tick_counter: 0,
        },
        &mut context,
    );
    assert_eq!(ticked.ants[0].x, GRID_WIDTH - 1);
    assert_eq!(ticked.ants[0].y, 0);
}

#[test]
fn ant_render_and_config_menu_match_contract() {
    let mut state = AntState::init(serde_json::json!({ "ants": [] })).unwrap();
    state.ants.push(AntAgent { x: 1, y: 2, dir: 0 });
    let model = AntState::render_model(&state);
    assert!(model.tiles[grid_index(1, 2)]);
    let menu = AntState::config_menu();
    assert_eq!(
        menu.iter()
            .map(|item| item.key.as_str())
            .collect::<Vec<_>>(),
        vec![
            "maxAnts",
            "autoSpawnInterval",
            "spawnStep",
            "spawnAnt",
            "clearGrid"
        ]
    );
}

#[test]
fn malformed_saved_state_normalizes_vectors_agents_parameters_and_counters() {
    let state = AntState::restore(serde_json::json!({
        "ants": [
            { "x": 999, "y": 1000, "dir": 9 },
            { "x": 2, "y": 3, "dir": 2 },
            { "x": 4, "y": 5, "dir": 1 }
        ],
        "cells": [true, "bad"],
        "triggerTypes": ["activate", "bad"],
        "maxAnts": 2,
        "autoSpawnInterval": -1,
        "spawnStep": 999,
        "tickCounter": u64::MAX
    }))
    .unwrap();

    assert_eq!(state.ants.len(), 2);
    assert_eq!(state.ants[0], AntAgent { x: 7, y: 0, dir: 1 });
    assert_eq!(state.ants[1], AntAgent { x: 2, y: 3, dir: 2 });
    assert_eq!(state.cells.len(), TILE_COUNT);
    assert!(state.cells[0]);
    assert_eq!(state.trigger_types.len(), TILE_COUNT);
    assert_eq!(state.trigger_types[0], TileTriggerType::Activate);
    assert_eq!(state.trigger_types[1], TileTriggerType::None);
    assert_eq!(state.max_ants, 2);
    assert_eq!(state.auto_spawn_interval, 0);
    assert_eq!(state.spawn_step, 63);
    assert_eq!(state.tick_counter, 0);

    let next = AntState::on_tick(state, &mut BehaviorContext::new());
    assert_eq!(next.cells.len(), TILE_COUNT);
    assert_eq!(next.trigger_types.len(), TILE_COUNT);
}

#[test]
fn missing_saved_state_seeds_default_but_explicit_empty_stays_empty() {
    assert_eq!(
        AntState::restore(serde_json::json!({})).unwrap().ants.len(),
        1
    );
    assert!(AntState::restore(serde_json::json!({ "ants": [] }))
        .unwrap()
        .ants
        .is_empty());
}

#[test]
fn scheduled_spawning_stops_at_capacity_and_zero_disables_it() {
    let mut context = BehaviorContext::new();
    let mut state = AntState::init(serde_json::json!({
        "ants": [],
        "maxAnts": 3,
        "autoSpawnInterval": 1,
        "spawnStep": 0
    }))
    .unwrap();
    for _ in 0..8 {
        state = AntState::on_tick(state, &mut context);
    }
    assert_eq!(state.ants.len(), 3);

    let state = AntState::init(serde_json::json!({
        "ants": [],
        "maxAnts": 3,
        "autoSpawnInterval": 0
    }))
    .unwrap();
    let state = AntState::on_tick(state, &mut context);
    assert!(state.ants.is_empty());
}

#[test]
fn notes_follow_the_drawn_tiles_on_the_same_step_and_dropped_ants_play_their_off() {
    let mut context = BehaviorContext::new();
    let mut state = AntState::init(serde_json::json!({ "autoSpawnInterval": 2 })).unwrap();
    for step in 0..40 {
        if step == 30 {
            assert!(state.ants.len() > 1);
            assert!(AntState::set_setting(
                &mut state,
                "maxAnts",
                &serde_json::json!(1)
            ));
        }
        let before = AntState::render_model(&state).tiles;
        state = AntState::on_tick(state, &mut context);
        let after = AntState::render_model(&state).tiles;
        assert_eq!(
            state.trigger_types,
            trigger_types_from_tiles(&before, &after),
            "step {step}"
        );
    }
    assert_eq!(state.ants.len(), 1);
}

fn seeded_run(seed: u64) -> Vec<Vec<AntAgent>> {
    crate::behavior_random::LayerRandom::new(Some(seed)).scope(|| {
        let mut context = BehaviorContext::new();
        let mut state = AntState::init(serde_json::json!({ "autoSpawnInterval": 2 })).unwrap();
        (0..24)
            .map(|_| {
                state = AntState::on_tick(state.clone(), &mut context);
                state.ants.clone()
            })
            .collect()
    })
}

#[test]
fn the_start_ant_and_scheduled_ants_follow_the_seed() {
    assert_eq!(seeded_run(3), seeded_run(3));
    assert_ne!(seeded_run(3), seeded_run(4));
}
