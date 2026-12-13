use super::*;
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

    assert!(life.set_behavior_setting("randomTickInterval", &json!(99)));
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

    assert!(kuramoto.set_behavior_setting("frequencySpread", &json!(0)));
    assert_eq!(saved(&kuramoto, "phases"), phases);
    let frequencies = saved(&kuramoto, "frequencies");
    assert!(frequencies.as_array().unwrap().iter().all(|f| f == 4));

    assert!(kuramoto.set_behavior_setting("frequencySpread", &json!(32)));
    let frequencies = saved(&kuramoto, "frequencies");
    assert!(frequencies.as_array().unwrap().iter().any(|f| f != 4));
}

#[test]
fn a_lava_lamp_blob_count_set_live_adds_and_removes_blobs_keeping_the_rest() {
    let mut lamp = engine(NativeBehavior::LavaLamp, Value::Null);
    let x = saved(&lamp, "x");

    assert!(lamp.set_behavior_setting("blobCount", &json!(7)));
    assert_eq!(saved(&lamp, "activeCount"), 7);
    assert_eq!(
        saved(&lamp, "x").as_array().unwrap()[..4],
        x.as_array().unwrap()[..4]
    );
    lamp.tick().unwrap();

    assert!(lamp.set_behavior_setting("blobCount", &json!(2)));
    assert_eq!(saved(&lamp, "activeCount"), 2);
    assert_eq!(saved(&lamp, "blobCount"), 2);
    lamp.tick().unwrap();
}

#[test]
fn a_pattern_setting_set_live_keeps_its_place_in_the_cycle() {
    let mut groove = engine(NativeBehavior::Groove, Value::Null);
    for _ in 0..5 {
        groove.tick().unwrap();
    }
    assert!(groove.set_behavior_setting("densityPct", &json!(80)));
    assert_eq!(saved(&groove, "phase"), 5);
    assert_eq!(saved(&groove, "densityPct"), 80);
}

#[test]
fn a_row_the_world_must_start_over_for_is_left_alone() {
    let mut pong = engine(NativeBehavior::Pong, Value::Null);
    let before = pong.serialized_state().unwrap();
    assert!(!pong.set_behavior_setting("paddleSize", &json!(4)));
    assert!(!pong.set_behavior_setting("noSuchRow", &json!(1)));
    assert_eq!(pong.serialized_state().unwrap(), before);
}
