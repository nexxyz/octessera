use super::*;
use crate::behavior::{BehaviorActionInput, BehaviorContext, DeviceInput, TileTriggerType};
use serde_json::json;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn menu_normalize_serialize_restore_quiet() {
    let menu = VinesState::config_menu();
    assert_eq!(menu[0].key, "growthPct");
    assert_eq!(menu[1].key, "branchPct");
    assert_eq!(menu[2].key, "pruneAge");
    assert_eq!(menu[3].key, "lightBiasPct");
    assert_eq!(menu[4].key, "plantSeed");
    assert_eq!(menu[5].key, "pruneVines");
    let state = VinesState::init(
        json!({"tiles":[9,"bad",2],"energy":[300],"ages":[300],"pruneAge":0,"growthPct":200}),
    )
    .unwrap();
    assert_eq!(state.tiles[0], 3);
    assert_eq!(state.tiles[1], 0);
    assert_eq!(state.energy[0], 255);
    assert_eq!(state.ages[0], 255);
    assert_eq!(state.prune_age, 1);
    assert_eq!(state.growth_pct, 100);
    assert!(state
        .trigger_types
        .iter()
        .all(|t| *t != TileTriggerType::Activate));
    let value = VinesState::save(&state).unwrap();
    assert!(value.get("triggerTypes").is_none());
    assert!(value.get("tickCounter").is_none());
    let restored = VinesState::restore(value.clone()).unwrap();
    assert_eq!(VinesState::save(&restored).unwrap(), value);
}

#[test]
fn grid_press_seed_and_prune_actions() {
    let mut ctx = context();
    let state = VinesState::init(json!({})).unwrap();
    let pressed = VinesState::on_input(state, DeviceInput::GridPress { x: 2, y: 2 }, &mut ctx);
    assert_eq!(pressed.tiles[grid_index(2, 2)], TIP);
    assert_eq!(pressed.energy[grid_index(2, 2)], 220);
    assert_eq!(
        pressed.trigger_types[grid_index(2, 2)],
        TileTriggerType::Activate
    );
    let pressed_again =
        VinesState::on_input(pressed, DeviceInput::GridPress { x: 2, y: 2 }, &mut ctx);
    assert_eq!(
        pressed_again.trigger_types[grid_index(2, 2)],
        TileTriggerType::Activate
    );
    let seeded = VinesState::on_input(
        pressed_again,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "plantSeed".into(),
        }),
        &mut ctx,
    );
    assert_eq!(seeded.tiles[grid_index(3, 0)], TIP);
    assert_eq!(
        seeded.trigger_types[grid_index(3, 0)],
        TileTriggerType::Activate
    );
    assert_eq!(
        seeded.trigger_types[grid_index(4, 0)],
        TileTriggerType::Activate
    );
    let mut tiles = vec![0; TILE_COUNT];
    let mut ages = vec![0; TILE_COUNT];
    for i in 0..10 {
        tiles[i] = STEM;
        ages[i] = i as u8;
    }
    let state = VinesState::init(json!({"tiles":tiles,"ages":ages})).unwrap();
    let pruned = VinesState::on_input(
        state,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "pruneVines".into(),
        }),
        &mut ctx,
    );
    assert_eq!(pruned.tiles[9], EMPTY);
    assert_eq!(pruned.trigger_types[9], TileTriggerType::Deactivate);
    assert_eq!(pruned.tiles[0], STEM);
}

#[test]
fn growth_branch_reservation_prune_and_edges() {
    let mut ctx = context();
    let mut tiles = vec![0; TILE_COUNT];
    tiles[grid_index(3, 0)] = TIP;
    let state = VinesState::init(
        json!({"tiles":tiles,"growthPct":100,"branchPct":100,"lightBiasPct":100,"pruneAge":2}),
    )
    .unwrap();
    let ticked = VinesState::on_tick(state, &mut ctx);
    assert_eq!(ticked.tiles[grid_index(3, 0)], STEM);
    assert_eq!(ticked.tiles[grid_index(4, 1)], TIP);
    assert_eq!(
        ticked.trigger_types[grid_index(4, 1)],
        TileTriggerType::Activate
    );
    assert!(ticked.tiles.iter().filter(|c| **c == TIP).count() <= 2);
    let mut tiles = vec![0; TILE_COUNT];
    let mut ages = vec![0; TILE_COUNT];
    tiles[grid_index(0, 0)] = STEM;
    ages[grid_index(0, 0)] = 2;
    let state =
        VinesState::init(json!({"tiles":tiles,"ages":ages,"pruneAge":2,"growthPct":100})).unwrap();
    let leaf = VinesState::on_tick(state, &mut ctx);
    assert_eq!(leaf.tiles[grid_index(0, 0)], LEAF);
    assert_eq!(
        leaf.trigger_types[grid_index(0, 0)],
        TileTriggerType::Activate
    );
    let removed = VinesState::on_tick(leaf, &mut ctx);
    assert_eq!(removed.tiles[grid_index(0, 0)], EMPTY);
    assert_eq!(
        removed.trigger_types[grid_index(0, 0)],
        TileTriggerType::Deactivate
    );
}

#[test]
fn default_avoids_consecutive_extremes_and_bounded_triggers() {
    let mut ctx = context();
    let mut state = VinesState::init(json!({})).unwrap();
    let mut full_run = 0;
    let mut empty_run = 0;
    for _ in 0..300 {
        state = VinesState::on_tick(state, &mut ctx);
        let visible = VinesState::render_model(&state).tiles;
        full_run = if visible.iter().all(|tile| *tile) {
            full_run + 1
        } else {
            0
        };
        empty_run = if visible.iter().all(|tile| !*tile) {
            empty_run + 1
        } else {
            0
        };
        assert!(full_run <= 1);
        assert!(empty_run <= 1);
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
        assert!(bursts <= 16);
    }
}

#[test]
fn a_boxed_in_tip_stops_and_a_full_grid_waits_without_replanting() {
    let mut tiles = vec![STEM; TILE_COUNT];
    tiles[grid_index(4, 4)] = TIP;
    let state = VinesState::init(json!({"tiles": tiles, "pruneAge": 64})).unwrap();
    let next = VinesState::on_tick(state, &mut context());
    assert_eq!(next.tiles[grid_index(4, 4)], STEM);
    assert!(!next.tiles.contains(&TIP));
    assert!(!next.trigger_types.contains(&TileTriggerType::Activate));
}

#[test]
fn a_vine_with_no_tips_sprouts_on_open_tiles_of_the_lowest_open_row() {
    crate::behavior_random::LayerRandom::new(Some(1)).scope(|| {
        let mut tiles = vec![EMPTY; TILE_COUNT];
        for x in 0..GRID_WIDTH {
            tiles[grid_index(x, 0)] = STEM;
        }
        let mut state =
            VinesState::init(json!({"tiles": tiles, "pruneAge": 64, "growthPct": 0})).unwrap();
        let mut sprouts = Vec::new();
        for _ in 0..8 {
            let before = state.tiles.clone();
            state.tiles.iter_mut().for_each(|tile| {
                if *tile == TIP {
                    *tile = EMPTY
                }
            });
            state = VinesState::on_tick(state, &mut context());
            let planted = (0..TILE_COUNT)
                .filter(|i| state.tiles[*i] == TIP)
                .collect::<Vec<_>>();
            assert_eq!(planted.len(), 3);
            for i in &planted {
                assert_eq!(i / GRID_WIDTH, 1, "the lowest row with room");
                assert_eq!(state.trigger_types[*i], TileTriggerType::Activate);
            }
            for i in (0..TILE_COUNT).filter(|i| before[*i] == STEM) {
                assert_ne!(state.trigger_types[i], TileTriggerType::Activate);
            }
            sprouts.push(planted);
        }
        sprouts.sort();
        sprouts.dedup();
        assert!(sprouts.len() > 1, "sprouts land on varied tiles");
    });
}
