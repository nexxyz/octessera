use super::*;
use crate::behavior::{BehaviorActionInput, BehaviorContext, DeviceInput, TileTriggerType};
use serde_json::json;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn menu_normalize_serialize_restore_quiet() {
    let menu = CoralState::config_menu();
    assert_eq!(menu[0].key, "growthPct");
    assert_eq!(menu[1].key, "competitionPct");
    assert_eq!(menu[2].key, "breakawayAge");
    assert_eq!(menu[3].key, "seedCoral");
    assert_eq!(menu[4].key, "breakCoral");
    let state = CoralState::init(
        json!({"tiles":[9,"bad",2],"ages":[300],"growthPct":200,"breakawayAge":0}),
    )
    .unwrap();
    assert_eq!(state.tiles[0], 3);
    assert_eq!(state.tiles[1], 0);
    assert_eq!(state.ages[0], 255);
    assert_eq!(state.growth_pct, 100);
    assert_eq!(state.breakaway_age, 1);
    assert!(state
        .trigger_types
        .iter()
        .all(|t| *t != TileTriggerType::Activate));
    let value = CoralState::save(&state).unwrap();
    assert!(value.get("triggerTypes").is_none());
    assert!(value.get("tickCounter").is_none());
    let restored = CoralState::restore(value.clone()).unwrap();
    assert_eq!(CoralState::save(&restored).unwrap(), value)
}

#[test]
fn grid_press_cycle_seed_and_break_actions() {
    let mut ctx = context();
    let state = CoralState::init(json!({})).unwrap();
    let a = CoralState::on_input(state, DeviceInput::GridPress { x: 0, y: 0 }, &mut ctx);
    assert_eq!(a.tiles[grid_index(0, 0)], A);
    assert_eq!(a.trigger_types[grid_index(0, 0)], TileTriggerType::Activate);
    let b = CoralState::on_input(a, DeviceInput::GridPress { x: 0, y: 0 }, &mut ctx);
    assert_eq!(b.tiles[grid_index(0, 0)], B);
    assert_eq!(b.trigger_types[grid_index(0, 0)], TileTriggerType::Activate);
    let empty = CoralState::on_input(b, DeviceInput::GridPress { x: 0, y: 0 }, &mut ctx);
    assert_eq!(empty.tiles[grid_index(0, 0)], EMPTY);
    assert_eq!(
        empty.trigger_types[grid_index(0, 0)],
        TileTriggerType::Deactivate
    );
    let skeleton = CoralState::init(json!({"tiles":[3]})).unwrap();
    let cycled = CoralState::on_input(skeleton, DeviceInput::GridPress { x: 0, y: 0 }, &mut ctx);
    assert_eq!(cycled.tiles[grid_index(0, 0)], A);
    assert_eq!(
        cycled.trigger_types[grid_index(0, 0)],
        TileTriggerType::Activate
    );
    let mut tiles = vec![0; TILE_COUNT];
    tiles[grid_index(1, 0)] = B;
    tiles[grid_index(2, 0)] = DEAD;
    let overwritten = CoralState::on_input(
        CoralState::init(json!({"tiles": tiles})).unwrap(),
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "seedCoral".into(),
        }),
        &mut ctx,
    );
    assert_eq!(overwritten.tiles[grid_index(1, 0)], A);
    assert_eq!(overwritten.tiles[grid_index(2, 0)], A);
    assert_eq!(
        overwritten.trigger_types[grid_index(1, 0)],
        TileTriggerType::Activate
    );
    assert_eq!(
        overwritten.trigger_types[grid_index(2, 0)],
        TileTriggerType::Activate
    );
    let seeded = CoralState::on_input(
        empty,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "seedCoral".into(),
        }),
        &mut ctx,
    );
    assert_eq!(seeded.tiles[grid_index(1, 0)], A);
    assert_eq!(seeded.tiles[grid_index(6, 0)], B);
    assert_eq!(
        seeded.trigger_types[grid_index(1, 0)],
        TileTriggerType::Activate
    );
    let broken = CoralState::on_input(
        seeded,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "breakCoral".into(),
        }),
        &mut ctx,
    );
    assert_eq!(
        broken.trigger_types[grid_index(1, 0)],
        TileTriggerType::Deactivate
    )
}

#[test]
fn growth_competition_breakaway_and_no_wrap() {
    let mut ctx = context();
    let mut tiles = vec![0; TILE_COUNT];
    tiles[grid_index(1, 0)] = A;
    tiles[grid_index(0, 1)] = B;
    let state =
        CoralState::init(json!({"tiles":tiles,"growthPct":100,"competitionPct":0})).unwrap();
    let grown = CoralState::on_tick(state, &mut ctx);
    assert_eq!(grown.tiles[grid_index(0, 0)], A);
    assert_eq!(
        grown.trigger_types[grid_index(0, 0)],
        TileTriggerType::Activate
    );
    assert_eq!(grown.tiles[grid_index(7, 0)], EMPTY);
    let mut tiles = vec![0; TILE_COUNT];
    tiles[grid_index(2, 2)] = A;
    tiles[grid_index(3, 2)] = B;
    let state = CoralState::init(
        json!({"tiles":tiles,"growthPct":0,"competitionPct":100,"breakawayAge":1}),
    )
    .unwrap();
    let competed = CoralState::on_tick(state, &mut ctx);
    assert_eq!(competed.tiles[grid_index(2, 2)], DEAD);
    assert_eq!(
        competed.trigger_types[grid_index(2, 2)],
        TileTriggerType::Deactivate
    );
    let cleared = CoralState::on_tick(competed, &mut ctx);
    assert_eq!(cleared.tiles[grid_index(2, 2)], EMPTY);
    assert_eq!(
        cleared.trigger_types[grid_index(2, 2)],
        TileTriggerType::None
    );
}

#[test]
fn default_avoids_consecutive_extremes_and_bounded_triggers() {
    let mut ctx = context();
    let mut state = CoralState::init(json!({})).unwrap();
    let mut full_run = 0;
    let mut empty_run = 0;
    for _ in 0..300 {
        state = CoralState::on_tick(state, &mut ctx);
        let visible = CoralState::render_model(&state).tiles;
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
fn old_polyps_bleach_into_dark_skeletons_and_a_dead_reef_is_reseeded() {
    let mut tiles = vec![0; TILE_COUNT];
    let mut ages = vec![0; TILE_COUNT];
    tiles[grid_index(4, 4)] = 1;
    ages[grid_index(4, 4)] = BLEACH_AGE - 1;
    let state = CoralState::init(json!({"tiles": tiles, "ages": ages, "growthPct": 0})).unwrap();
    let next = CoralState::on_tick(state, &mut context());
    let i = grid_index(4, 4);
    assert_eq!(next.tiles[i], DEAD);
    assert!(!CoralState::render_model(&next).tiles[i]);
    assert_eq!(next.trigger_types[i], TileTriggerType::Deactivate);
    assert!(next.tiles.iter().any(|tile| matches!(*tile, A | B)));
}

#[test]
fn competition_holds_back_growth_from_a_lone_colony_tile() {
    let grown = |competition: u8| {
        (0..40u64)
            .filter(|tick| {
                let mut tiles = vec![EMPTY; TILE_COUNT];
                tiles[grid_index(4, 4)] = A;
                let mut state = CoralState::init(json!({
                    "tiles": tiles, "growthPct": 100, "competitionPct": competition
                }))
                .unwrap();
                state.tick_counter = *tick;
                let next = CoralState::on_tick(state, &mut context());
                next.tiles[grid_index(5, 4)] == A
            })
            .count()
    };
    assert_eq!(grown(0), 40);
    let held = grown(100);
    assert!((3..25).contains(&held), "{held} of 40");
}

#[test]
fn break_coral_clears_every_skeleton_and_still_knocks_off_living_tiles() {
    let mut tiles = vec![DEAD; TILE_COUNT];
    for x in 0..3 {
        tiles[grid_index(x, 0)] = A;
    }
    let broken = CoralState::on_input(
        CoralState::init(json!({ "tiles": tiles })).unwrap(),
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "breakCoral".into(),
        }),
        &mut BehaviorContext::new(),
    );
    assert!(broken.tiles.iter().all(|tile| *tile == EMPTY));
    assert_eq!(
        broken.trigger_types[grid_index(0, 0)],
        TileTriggerType::Deactivate
    );
}
