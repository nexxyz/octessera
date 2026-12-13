use super::*;
use crate::{BehaviorConfigItemType, BehaviorRenderModel};
use serde_json::json;

fn engine(behavior: NativeBehavior, behavior_config: Value) -> NativeLayerEngine {
    NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior,
        behavior_config,
        ..base_config()
    })
    .unwrap()
}

fn saved(engine: &NativeLayerEngine, field: &str) -> Value {
    engine.serialized_state().unwrap()[field].clone()
}

#[test]
fn a_life_interval_set_live_keeps_the_cells_and_spawns_at_the_new_interval() {
    let mut life = engine(
        NativeBehavior::Life,
        json!({ "cells": [], "randomCellsPerTick": 1, "randomTickInterval": 1 }),
    );
    life.on_input(DeviceInput::GridPress { x: 6, y: 6 })
        .unwrap();
    let cells = saved(&life, "cells");

    assert!(life
        .set_behavior_setting("randomTickInterval", &json!(99))
        .is_some());
    assert_eq!(saved(&life, "randomTickInterval"), 20);
    assert_eq!(saved(&life, "cells"), cells);

    let spawned = life.tick().unwrap();
    assert_eq!(spawned.model.tiles.iter().filter(|lit| **lit).count(), 1);
    let quiet = life.tick().unwrap();
    assert!(quiet.model.tiles.iter().all(|lit| !lit));
}

#[test]
fn a_kuramoto_spread_set_live_retunes_the_oscillators_and_keeps_their_phases() {
    let mut kuramoto = engine(NativeBehavior::Kuramoto, Value::Null);
    let phases = saved(&kuramoto, "phases");

    assert!(kuramoto
        .set_behavior_setting("frequencySpread", &json!(0))
        .is_some());
    assert_eq!(saved(&kuramoto, "phases"), phases);
    let frequencies = saved(&kuramoto, "frequencies");
    assert!(frequencies.as_array().unwrap().iter().all(|f| f == 4));

    assert!(kuramoto
        .set_behavior_setting("frequencySpread", &json!(32))
        .is_some());
    let frequencies = saved(&kuramoto, "frequencies");
    assert!(frequencies.as_array().unwrap().iter().any(|f| f != 4));
}

#[test]
fn a_lava_lamp_blob_count_set_live_adds_and_removes_blobs_on_the_next_step() {
    let mut lamp = engine(NativeBehavior::LavaLamp, Value::Null);

    assert!(lamp.set_behavior_setting("blobCount", &json!(7)).is_some());
    assert_eq!(saved(&lamp, "activeCount"), 4);
    lamp.tick().unwrap();
    assert_eq!(saved(&lamp, "activeCount"), 7);

    assert!(lamp.set_behavior_setting("blobCount", &json!(2)).is_some());
    lamp.tick().unwrap();
    assert_eq!(saved(&lamp, "activeCount"), 2);
    assert_eq!(saved(&lamp, "blobCount"), 2);
}

#[test]
fn a_pattern_setting_set_live_keeps_its_place_in_the_cycle() {
    let mut groove = engine(NativeBehavior::Groove, Value::Null);
    for _ in 0..5 {
        groove.tick().unwrap();
    }
    let tiles = saved(&groove, "tiles");
    assert!(groove
        .set_behavior_setting("densityPct", &json!(80))
        .is_some());
    assert_eq!(saved(&groove, "phase"), 5);
    assert_eq!(saved(&groove, "densityPct"), 80);
    assert_eq!(saved(&groove, "tiles"), tiles);
}

#[test]
fn a_row_the_world_must_start_over_for_is_left_alone() {
    let mut pong = engine(NativeBehavior::Pong, Value::Null);
    let before = pong.serialized_state().unwrap();
    assert!(pong.set_behavior_setting("paddleSize", &json!(4)).is_none());
    assert!(pong.set_behavior_setting("noSuchRow", &json!(1)).is_none());
    assert_eq!(pong.serialized_state().unwrap(), before);
}

fn lit(model: &BehaviorRenderModel) -> Vec<bool> {
    model.tiles.clone()
}

/// Setting a row on a running world changes no lit tile and no trigger before the next step, so
/// that step's transitions, and the Offs they play, cover every tile the new value darkens.
#[test]
fn setting_a_row_live_leaves_the_grid_to_the_next_step() {
    for behavior in NativeBehavior::ALL {
        let mut world = engine(behavior, Value::Null);
        for _ in 0..6 {
            world.tick().unwrap();
        }
        let rows = behavior
            .config_menu(world.state())
            .unwrap()
            .unwrap_or_default();
        for row in rows {
            let values = match row.item_type {
                BehaviorConfigItemType::Action => continue,
                BehaviorConfigItemType::Bool => vec![json!(false), json!(true)],
                BehaviorConfigItemType::Enum => row
                    .options
                    .clone()
                    .unwrap()
                    .into_iter()
                    .map(Value::from)
                    .collect(),
                BehaviorConfigItemType::Number => {
                    vec![json!(row.min.unwrap_or(0)), json!(row.max.unwrap_or(127))]
                }
            };
            for value in values {
                let before = world.model().unwrap();
                world.set_behavior_setting(&row.key, &value);
                let after = world.model().unwrap();
                assert_eq!(
                    (lit(&before), &before.trigger_types),
                    (lit(&after), &after.trigger_types),
                    "{} {} {value}",
                    behavior.id(),
                    row.key
                );
                world.tick().unwrap();
            }
        }
    }
}

/// Every tile a live setting darkens gets its Deactivate on the next step: a Lava Lamp losing
/// blobs and a Groove losing density.
#[test]
fn tiles_a_live_setting_darkens_deactivate_on_the_next_step() {
    for (behavior, key, from, to) in [
        (NativeBehavior::LavaLamp, "blobCount", 8, 1),
        (NativeBehavior::Groove, "densityPct", 80, 10),
    ] {
        let mut world = engine(behavior, Value::Null);
        world.set_behavior_setting(key, &json!(from)).unwrap();
        for _ in 0..4 {
            world.tick().unwrap();
        }
        let before = lit(&world.model().unwrap());
        world.set_behavior_setting(key, &json!(to)).unwrap();
        let step = world.tick().unwrap();
        let darkened = (0..before.len())
            .filter(|tile| before[*tile] && !step.model.tiles[*tile])
            .collect::<Vec<_>>();
        assert!(!darkened.is_empty(), "{}", behavior.id());
        let triggers = step.model.trigger_types.unwrap();
        for tile in darkened {
            assert_eq!(
                triggers[tile],
                crate::TileTriggerType::Deactivate,
                "{} tile {tile}",
                behavior.id()
            );
        }
    }
}
