use super::*;
use crate::behavior::{BehaviorActionInput, BehaviorContext, DeviceInput, TileTriggerType};
use serde_json::json;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn menu_serialize_restore_quiet() {
    let menu = RiversState::config_menu();
    assert_eq!(menu[0].key, "rainPct");
    assert_eq!(menu[1].key, "flowPct");
    assert_eq!(menu[2].key, "erosionPct");
    assert_eq!(menu[3].key, "evaporationPct");
    assert_eq!(menu[4].key, "rainBurst");
    assert_eq!(menu[5].key, "resetTerrain");
    let state =
        RiversState::init(json!({"height":[300],"water":[40],"sediment":[9],"rainPct":200}))
            .unwrap();
    assert_eq!(state.height[0], 255);
    assert_eq!(state.height[1], default_height()[1]);
    assert_eq!(state.water[0], 40);
    assert_eq!(state.rain_pct, 100);
    assert!(state
        .trigger_types
        .iter()
        .all(|t| *t != TileTriggerType::Activate));
    let value = RiversState::save(&state).unwrap();
    assert!(value.get("triggerTypes").is_none());
    assert!(value.get("tickCounter").is_none());
    let restored = RiversState::restore(value.clone()).unwrap();
    assert_eq!(RiversState::save(&restored).unwrap(), value)
}

#[test]
fn grid_actions_and_reset() {
    let mut ctx = context();
    let state = RiversState::init(json!({})).unwrap();
    assert!(state
        .water
        .iter()
        .all(|water| *water == DAMP && *water < VISIBLE));
    let state = RiversState::init(json!({ "water": vec![0; TILE_COUNT] })).unwrap();
    let pressed = RiversState::on_input(state, DeviceInput::GridPress { x: 0, y: 0 }, &mut ctx);
    assert_eq!(pressed.water[grid_index(0, 0)], 96);
    assert_eq!(
        pressed.trigger_types[grid_index(0, 0)],
        TileTriggerType::Activate
    );
    let burst = RiversState::on_input(
        pressed,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "rainBurst".into(),
        }),
        &mut ctx,
    );
    assert_eq!(burst.water[grid_index(1, 6)], 64);
    assert_eq!(
        burst.trigger_types[grid_index(1, 6)],
        TileTriggerType::Activate
    );
    let reset = RiversState::on_input(
        burst,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "resetTerrain".into(),
        }),
        &mut ctx,
    );
    let fresh = RiversState::init(serde_json::json!({})).unwrap();
    assert_eq!(
        (&reset.height, &reset.water, &reset.sediment),
        (&fresh.height, &fresh.water, &fresh.sediment)
    );
    assert_eq!(
        reset.trigger_types[grid_index(1, 6)],
        TileTriggerType::Deactivate
    )
}

#[test]
fn flow_erosion_evaporation_status() {
    let mut ctx = context();
    let mut h = vec![100; TILE_COUNT];
    h[grid_index(0, 0)] = 100;
    h[grid_index(1, 0)] = 0;
    let mut w = vec![0; TILE_COUNT];
    w[grid_index(0, 0)] = 64;
    let state = RiversState::init(
        json!({"height":h,"water":w,"rainPct":0,"flowPct":50,"erosionPct":100,"evaporationPct":0}),
    )
    .unwrap();
    let ticked = RiversState::on_tick(state, &mut ctx);
    assert!(ticked.water[grid_index(1, 0)] > 0);
    assert_eq!(ticked.height[grid_index(0, 0)], 99);
    let mut h = vec![100; TILE_COUNT];
    h[grid_index(0, 0)] = 100;
    h[grid_index(1, 0)] = 0;
    let mut w = vec![0; TILE_COUNT];
    w[grid_index(0, 0)] = 64;
    let state = RiversState::init(
        json!({"height":h,"water":w,"rainPct":0,"flowPct":0,"erosionPct":100,"evaporationPct":0}),
    )
    .unwrap();
    let ticked = RiversState::on_tick(state, &mut ctx);
    assert_eq!(ticked.water[grid_index(0, 0)], 64);
    assert_eq!(ticked.water[grid_index(1, 0)], 0);
    let mut state = RiversState::init(
        json!({"water":[VISIBLE],"rainPct":0,"flowPct":0,"erosionPct":0,"evaporationPct":100}),
    )
    .unwrap();
    state.played = crate::behaviors::native_impl::grid_transitions::PlayedTiles::all_sounding();
    let ticked = RiversState::on_tick(state, &mut ctx);
    assert!(ticked.water[0] < VISIBLE);
    assert_eq!(ticked.trigger_types[0], TileTriggerType::Deactivate);
}

#[test]
fn rain_runs_down_the_panel_and_spills_off_the_bottom_edge() {
    let mut ctx = context();
    let height = default_height();
    assert!(height[grid_index(3, GRID_HEIGHT - 1)] > height[grid_index(3, 0)]);
    let mut water = vec![0; TILE_COUNT];
    water[grid_index(3, 0)] = 200;
    let state = RiversState::init(json!({
        "water": water, "rainPct": 0, "flowPct": 50, "erosionPct": 0, "evaporationPct": 0
    }))
    .unwrap();
    let ticked = (0..8).fold(state, |state, _| RiversState::on_tick(state, &mut ctx));
    let total = ticked
        .water
        .iter()
        .map(|water| u32::from(*water))
        .sum::<u32>();
    assert!(total < 200, "{total}");
}

#[test]
fn rain_that_runs_off_before_its_tile_shows_does_not_activate_it() {
    let mut ctx = context();
    let state = RiversState::init(json!({ "rainPct": 100, "evaporationPct": 0 })).unwrap();
    let ticked = RiversState::on_tick(state, &mut ctx);
    let activated: Vec<_> = (0..TILE_COUNT)
        .filter(|i| ticked.trigger_types[*i] == TileTriggerType::Activate)
        .collect();
    assert!(!activated.is_empty());
    assert!(activated.iter().all(|i| ticked.water[*i] >= VISIBLE));
}
