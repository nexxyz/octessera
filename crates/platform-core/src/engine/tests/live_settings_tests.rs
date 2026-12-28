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

    let interval = life
        .state()
        .fit_setting("randomTickInterval", &json!(99))
        .unwrap();
    assert_eq!(interval, 20);
    assert!(life.set_behavior_setting("randomTickInterval", &interval));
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
fn a_lava_lamp_blob_count_set_live_adds_and_removes_blobs_on_the_next_step() {
    let mut lamp = engine(NativeBehavior::LavaLamp, Value::Null);

    assert!(lamp.set_behavior_setting("blobCount", &json!(7)));
    assert_eq!(saved(&lamp, "activeCount"), 4);
    lamp.tick().unwrap();
    assert_eq!(saved(&lamp, "activeCount"), 7);

    assert!(lamp.set_behavior_setting("blobCount", &json!(2)));
    lamp.tick().unwrap();
    assert_eq!(saved(&lamp, "activeCount"), 2);
    assert_eq!(saved(&lamp, "blobCount"), 2);
}

/// A lamp saved after a merge left fewer blobs than its Blob Count restores with that count and
/// keeps it through its first step.
#[test]
fn a_lava_lamp_restored_after_a_merge_keeps_its_blob_count() {
    let calm = json!({ "heatPct": 0, "mergePct": 0 });
    let mut saved_state = engine(NativeBehavior::LavaLamp, calm.clone())
        .serialized_state()
        .unwrap();
    saved_state["activeCount"] = json!(3);
    saved_state["blobCount"] = json!(4);
    let mut restored = NativeLayerEngine::from_serialized_state(
        NativeLayerEngineConfig {
            behavior: NativeBehavior::LavaLamp,
            behavior_config: calm,
            ..base_config()
        },
        saved_state,
    )
    .unwrap();

    restored.tick().unwrap();

    assert_eq!(saved(&restored, "activeCount"), 3);
}

#[test]
fn a_pattern_setting_set_live_keeps_its_place_in_the_cycle() {
    let mut groove = engine(NativeBehavior::Groove, Value::Null);
    for _ in 0..5 {
        groove.tick().unwrap();
    }
    let tiles = saved(&groove, "tiles");
    assert!(groove.set_behavior_setting("densityPct", &json!(80)));
    assert_eq!(saved(&groove, "phase"), 5);
    assert_eq!(saved(&groove, "densityPct"), 80);
    assert_eq!(saved(&groove, "tiles"), tiles);
}

#[test]
fn a_row_the_world_must_start_over_for_is_left_alone() {
    let mut blockout = engine(NativeBehavior::Blockout, Value::Null);
    let before = blockout.serialized_state().unwrap();
    assert!(!blockout.set_behavior_setting("startRows", &json!(1)));
    assert!(!blockout.set_behavior_setting("noSuchRow", &json!(1)));
    assert_eq!(blockout.serialized_state().unwrap(), before);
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

/// Every tile a live setting darkens whose note its world played gets its Deactivate on the next
/// step: a Lava Lamp losing blobs and a Groove losing density.
#[test]
fn tiles_a_live_setting_darkens_deactivate_on_the_next_step() {
    for (behavior, key, from, to) in [
        (NativeBehavior::LavaLamp, "blobCount", 8, 1),
        (NativeBehavior::Groove, "densityPct", 80, 10),
    ] {
        let mut world = engine(behavior, Value::Null);
        assert!(world.set_behavior_setting(key, &json!(from)));
        let mut played = [false; GRID_WIDTH * GRID_HEIGHT];
        for _ in 0..4 {
            let triggers = world.tick().unwrap().model.trigger_types.unwrap();
            for (played, trigger) in played.iter_mut().zip(triggers) {
                match trigger {
                    crate::TileTriggerType::Activate => *played = true,
                    crate::TileTriggerType::Deactivate => *played = false,
                    _ => {}
                }
            }
        }
        let before = lit(&world.model().unwrap());
        assert!(world.set_behavior_setting(key, &json!(to)));
        let step = world.tick().unwrap();
        let darkened = (0..before.len())
            .filter(|tile| before[*tile] && !step.model.tiles[*tile] && played[*tile])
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

/// Another page put in view between steps plays as a page turn does: the next step ends the old
/// page's tiles, strikes the new one's and leaves a tile lit on both alone.
#[test]
fn a_page_put_in_view_plays_its_change_on_the_next_step() {
    let page = |x: usize, lit: [usize; 2]| {
        let tiles = (0..64).map(|tile| lit.contains(&tile)).collect::<Vec<_>>();
        json!({ "x": x, "y": 1, "tiles": tiles })
    };
    let pages = json!([page(1, [3, 9]), page(2, [9, 20])]);
    let mut config = NativeLayerEngineConfig {
        behavior: NativeBehavior::Sequencer,
        ..base_config()
    };
    config.mapping_config.deactivate.action = crate::TriggerAction::NoteOff;
    let saved = json!({ "pagesX": 3, "pageX": 3, "tiles": [], "pages": pages });
    let mut sequencer = NativeLayerEngine::from_serialized_state(config, saved).unwrap();
    assert!(sequencer.set_behavior_setting("pageX", &json!(1)));
    sequencer.tick().unwrap();
    assert!(sequencer.set_behavior_setting("pageX", &json!(2)));
    let mut played = sequencer
        .tick()
        .unwrap()
        .event_intents
        .iter()
        .flatten()
        .map(|intent| (intent.y * GRID_WIDTH + intent.x, intent.kind))
        .collect::<Vec<_>>();
    played.sort_by_key(|(tile, _)| *tile);
    let expected = [
        (3, crate::TileTriggerKind::Deactivate),
        (20, crate::TileTriggerKind::Activate),
    ];
    assert_eq!(played, expected);
}
