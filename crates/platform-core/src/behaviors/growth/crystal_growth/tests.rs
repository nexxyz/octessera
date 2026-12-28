use super::*;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

fn empty_state(symmetry: &str) -> CrystalGrowthState {
    let mut state = CrystalGrowthState::init(serde_json::json!({
        "growthChancePct": 100,
        "seedInterval": 0,
        "cellLife": 0,
        "symmetry": symmetry
    }))
    .unwrap();
    state.cells = vec![EMPTY; TILE_COUNT];
    state.ages = vec![0; TILE_COUNT];
    state.trigger_types = vec![TileTriggerType::None; TILE_COUNT];
    state
}

#[test]
fn init_menu_and_palette_contract() {
    let state = CrystalGrowthState::init(serde_json::json!({})).unwrap();
    assert_eq!(state.cells.len(), TILE_COUNT);
    assert_eq!(state.ages.len(), TILE_COUNT);
    assert_eq!(state.trigger_types.len(), TILE_COUNT);
    assert!(state.cells.iter().any(|cell| *cell != EMPTY));

    let menu = CrystalGrowthState::config_menu();
    assert_eq!(menu[0].key, "growthChancePct");
    assert_eq!(menu[0].min, Some(0));
    assert_eq!(menu[0].max, Some(100));
    assert_eq!(menu[1].key, "seedInterval");
    assert_eq!(menu[1].max, Some(64));
    assert_eq!(menu[2].key, "seedStep");
    assert_eq!(menu[2].max, Some(63));
    assert_eq!(menu[3].key, "cellLife");
    assert_eq!(menu[3].max, Some(256));
    assert_eq!(menu[4].key, "symmetry");
    assert_eq!(
        menu[4].options.as_ref().unwrap(),
        &vec!["cross", "diagonal", "snowflake"]
    );
    assert_eq!(menu[5].key, "seedCrystal");

    let model = CrystalGrowthState::render_model(&state);
    assert_eq!(model.palette.active, [220, 255, 255]);
    assert_eq!(model.palette.stable, [40, 180, 255]);
}

#[test]
fn grid_press_exact_tile_empty_activate_existing_stable() {
    let mut context = context();
    let state = empty_state("cross");
    let state =
        CrystalGrowthState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert_ne!(state.cells[grid_index(2, 3)], EMPTY);
    assert_eq!(
        state.trigger_types[grid_index(2, 3)],
        TileTriggerType::Activate
    );

    let state =
        CrystalGrowthState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert_ne!(state.cells[grid_index(2, 3)], EMPTY);
    assert_eq!(state.ages[grid_index(2, 3)], 0);
    assert_eq!(
        state.trigger_types[grid_index(2, 3)],
        TileTriggerType::Stable
    );
}

#[test]
fn action_seed_handles_empty_and_full_grid() {
    let mut context = context();
    let state = empty_state("cross");
    let state = CrystalGrowthState::on_input(
        state,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "seedCrystal".into(),
        }),
        &mut context,
    );
    assert_eq!(state.cells.iter().filter(|cell| **cell != EMPTY).count(), 1);
    assert_eq!(
        state
            .trigger_types
            .iter()
            .filter(|trigger| **trigger == TileTriggerType::Activate)
            .count(),
        1
    );

    let mut full = state;
    full.cells = vec![1; TILE_COUNT];
    full.ages = vec![7; TILE_COUNT];
    let full = CrystalGrowthState::on_input(
        full,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "seedCrystal".into(),
        }),
        &mut context,
    );
    assert!(full.cells.iter().all(|cell| *cell != EMPTY));
    assert!(full
        .trigger_types
        .iter()
        .all(|trigger| *trigger == TileTriggerType::Stable));
    assert!(full.ages.contains(&0));
}

#[test]
fn deterministic_growth_matches_symmetry_without_cascade_or_wrap() {
    let mut context = context();
    let mut cross = empty_state("cross");
    cross.cells[grid_index(0, 0)] = 1;
    let cross = CrystalGrowthState::on_tick(cross, &mut context);
    assert_ne!(cross.cells[grid_index(1, 0)], EMPTY);
    assert_ne!(cross.cells[grid_index(0, 1)], EMPTY);
    assert_eq!(cross.cells[grid_index(1, 1)], EMPTY);
    assert_eq!(
        cross.trigger_types[grid_index(1, 0)],
        TileTriggerType::Activate
    );

    let mut diagonal = empty_state("diagonal");
    diagonal.cells[grid_index(1, 1)] = 1;
    let diagonal = CrystalGrowthState::on_tick(diagonal, &mut context);
    assert_ne!(diagonal.cells[grid_index(0, 0)], EMPTY);
    assert_ne!(diagonal.cells[grid_index(2, 2)], EMPTY);
    assert_eq!(diagonal.cells[grid_index(1, 0)], EMPTY);

    let mut snow = empty_state("snowflake");
    snow.cells[grid_index(1, 2)] = 1;
    let snow = CrystalGrowthState::on_tick(snow, &mut context);
    assert_ne!(snow.cells[grid_index(2, 3)], EMPTY);
    assert_ne!(snow.cells[grid_index(0, 1)], EMPTY);
    assert_eq!(snow.cells[grid_index(2, 1)], EMPTY);
}

#[test]
fn cell_life_dissolves_and_empty_grid_reseeds() {
    let mut context = context();
    let mut state = empty_state("cross");
    state.cell_life = 1;
    state.growth_chance_pct = 0;
    state.cells[grid_index(2, 2)] = 1;
    let state = CrystalGrowthState::on_tick(state, &mut context);
    assert!(state.cells.iter().any(|cell| *cell != EMPTY));
    assert_eq!(
        state.trigger_types[grid_index(2, 2)],
        TileTriggerType::Deactivate
    );
    assert_eq!(
        state
            .trigger_types
            .iter()
            .filter(|trigger| **trigger == TileTriggerType::Activate)
            .count(),
        1
    );
}

#[test]
fn malformed_short_state_normalizes_and_serializes() {
    let state = CrystalGrowthState::restore(serde_json::json!({
        "cells": [9, 2],
        "ages": [999999],
        "triggerTypes": [],
        "growthChancePct": 999,
        "seedInterval": 999,
        "seedStep": 999,
        "cellLife": 999,
        "symmetry": "bad",
        "tickCounter": 42
    }))
    .unwrap();
    assert_eq!(state.cells[0], MAX_PHASE);
    assert_eq!(state.cells.len(), TILE_COUNT);
    assert_eq!(state.ages.len(), TILE_COUNT);
    assert_eq!(state.trigger_types.len(), TILE_COUNT);
    assert_eq!(state.growth_chance_pct, 100);
    assert_eq!(state.seed_interval, 64);
    assert_eq!(state.seed_step, 63);
    assert_eq!(state.cell_life, 256);
    assert_eq!(state.symmetry, "cross");
    let serialized = CrystalGrowthState::save(&state).unwrap();
    assert!(serialized.get("tickCounter").is_none());
    assert!(serialized.get("triggerTypes").is_none());
    assert_eq!(serialized.get("symmetry").unwrap(), "cross");
}

#[test]
fn restored_crystals_are_stable_and_serialization_is_stable() {
    let mut state = empty_state("cross");
    state.cells[grid_index(1, 1)] = 2;
    state.ages[grid_index(1, 1)] = 7;
    state.trigger_types[grid_index(1, 1)] = TileTriggerType::Activate;
    state.tick_counter = 9;

    let serialized = CrystalGrowthState::save(&state).unwrap();
    assert!(serialized.get("triggerTypes").is_none());
    assert!(serialized.get("tickCounter").is_none());

    let restored = CrystalGrowthState::restore(serialized.clone()).unwrap();
    assert_eq!(
        restored.trigger_types[grid_index(1, 1)],
        TileTriggerType::Stable
    );
    assert!(!restored.trigger_types.contains(&TileTriggerType::Activate));
    assert_eq!(CrystalGrowthState::save(&restored).unwrap(), serialized);
}

#[test]
fn default_tail_stays_bounded_and_non_terminal() {
    let mut context = context();
    let mut state = CrystalGrowthState::init(serde_json::json!({})).unwrap();
    let mut same = 0;
    let mut terminal = 0;
    let mut previous = visible(&state.cells);
    for _ in 0..300 {
        state = CrystalGrowthState::on_tick(state, &mut context);
        let next = visible(&state.cells);
        same = if next == previous { same + 1 } else { 0 };
        terminal = if next.iter().all(|cell| *cell) || next.iter().all(|cell| !*cell) {
            terminal + 1
        } else {
            0
        };
        assert!(same < 16, "{same}");
        assert!(terminal <= 2);
        let bursts = state
            .trigger_types
            .iter()
            .filter(|trigger| {
                matches!(
                    trigger,
                    TileTriggerType::Activate | TileTriggerType::Deactivate
                )
            })
            .count();
        assert!(bursts <= 24);
        previous = next;
    }
}

#[test]
fn a_full_grid_breaks_off_a_crystal_at_once_and_a_nearly_full_one_every_few_ticks() {
    let mut context = context();
    let mut state = empty_state("cross");
    state.growth_chance_pct = 0;
    state.cells = vec![1; TILE_COUNT];
    let holes =
        |state: &CrystalGrowthState| state.cells.iter().filter(|cell| **cell == EMPTY).count();
    let mut broken_off = 0;
    for _ in 0..100 {
        let nearly_full = (0..TILE_COUNT).map(|index| u8::from(index > 0));
        state.cells = nearly_full.collect();
        state = CrystalGrowthState::on_tick(state, &mut context);
        let ended = state.trigger_types.iter();
        let ended = ended.filter(|trigger| **trigger == TileTriggerType::Deactivate);
        assert_eq!(ended.count(), holes(&state) - 1, "at most one a tick");
        broken_off += holes(&state) - 1;
    }
    assert!((20..=47).contains(&broken_off), "{broken_off}");
    state.cells = vec![1; TILE_COUNT];
    assert_eq!(holes(&CrystalGrowthState::on_tick(state, &mut context)), 1);
}

#[test]
fn a_grid_with_four_holes_is_not_thinned_so_its_crystals_age_out() {
    let mut context = context();
    let mut state = empty_state("cross");
    state.growth_chance_pct = 0;
    state.cell_life = 3;
    state.cells = vec![1; TILE_COUNT];
    for index in 0..4 {
        state.cells[index] = EMPTY;
    }
    for _ in 0..2 {
        state = CrystalGrowthState::on_tick(state, &mut context);
        assert_eq!(state.cells.iter().filter(|cell| **cell == EMPTY).count(), 4);
    }
    let state = CrystalGrowthState::on_tick(state, &mut context);
    assert!(state.cells.iter().filter(|cell| **cell != EMPTY).count() <= 1);
}

#[test]
fn growth_leaves_the_last_tile_open() {
    let mut context = context();
    let mut state = empty_state("cross");
    state.cells = vec![1; TILE_COUNT];
    state.cells[0] = EMPTY;
    state.tick_counter = 1;
    let state = CrystalGrowthState::on_tick(state, &mut context);
    assert_eq!(state.cells[0], EMPTY);
    assert_eq!(state.cells.iter().filter(|cell| **cell == EMPTY).count(), 1);
}
