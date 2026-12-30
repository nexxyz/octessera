//! An event whose intensity the layer's Offset brings to 0 starts no note: as a MIDI note-on at
//! velocity 0 it ends its tile's note, and only while that tile has one sounding.

use super::*;
use crate::IntensityScale;

const SILENT: IntensityScale = IntensityScale {
    amount_pct: 100,
    offset: -127,
};

/// A Life block on a direct layer whose Hold plays its four tiles again every step.
fn holding_block() -> NativeLayerEngine {
    let mut cells = vec![false; GRID_WIDTH * GRID_HEIGHT];
    for (x, y) in [(1, 1), (2, 1), (1, 2), (2, 2)] {
        cells[crate::grid_index(x, y)] = true;
    }
    let mut mapping_config = default_mapping_config();
    mapping_config.stable.action = TriggerAction::NoteOn;
    NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Life,
        behavior_config: serde_json::json!({ "cells": cells }),
        mapping_config,
        ..base_config()
    })
    .unwrap()
}

fn counts(tick: &NativeTickResult) -> (usize, usize) {
    let ons = tick
        .events
        .iter()
        .filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
        .count();
    (ons, tick.events.len() - ons)
}

fn with_intensity(engine: &mut NativeLayerEngine, intensity: IntensityScale) {
    let mut mapping = engine.mapping_config().clone();
    mapping.intensity = intensity;
    engine.set_mapping_config(mapping);
}

#[test]
fn a_hold_repeat_at_intensity_0_ends_its_note_once_and_a_later_one_starts_it_again() {
    let mut engine = holding_block();
    assert_eq!(counts(&engine.tick().unwrap()), (4, 0));
    with_intensity(&mut engine, SILENT);
    let silenced = engine.tick().unwrap();
    assert_eq!(counts(&silenced), (0, 4));
    assert!(silenced
        .event_intents
        .iter()
        .flatten()
        .all(|intent| intent.intensity == 0));
    assert_eq!(counts(&engine.tick().unwrap()), (0, 0));
    with_intensity(&mut engine, IntensityScale::default());
    assert_eq!(counts(&engine.tick().unwrap()), (4, 0));
}

#[test]
fn a_tile_with_no_note_sounding_plays_nothing_at_intensity_0() {
    let mut engine = holding_block();
    with_intensity(&mut engine, SILENT);
    for _ in 0..3 {
        assert_eq!(counts(&engine.tick().unwrap()), (0, 0));
    }
}

#[test]
fn a_scanning_layer_at_intensity_0_ends_no_note_it_never_started_but_keeps_its_offs() {
    let mut mapping_config = default_mapping_config();
    mapping_config.stable.action = TriggerAction::NoteOn;
    mapping_config.intensity = SILENT;
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Sequencer,
        interpretation_profile: InterpretationProfile {
            id: "scan".into(),
            event: InterpretationEventProfile { enabled: false },
            state: InterpretationStateProfile {
                enabled: true,
                tick: TickStrategy::ScanColumnActive {
                    sections: None,
                    direction: crate::ScanDirection::Forward,
                    repeat_mapping: false,
                },
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 1 },
        },
        mapping_config,
        ..base_config()
    })
    .unwrap();
    for (x, y) in [(0, 0), (1, 0), (3, 2), (5, 5)] {
        engine.on_input(DeviceInput::GridPress { x, y }).unwrap();
    }
    // Its Offs are note-offs of their own, which pass as they always do; no On or Hold plays.
    for _ in 0..2 * GRID_WIDTH {
        let tick = engine.tick().unwrap();
        assert_eq!(counts(&tick).0, 0);
        assert!(tick
            .event_intents
            .iter()
            .flatten()
            .all(|intent| intent.kind == TileTriggerKind::Deactivate));
    }
}

/// A live press at intensity 0 reaches the runtime, which plays its note-off, only on a tile
/// whose note is sounding, so the tile's count and what sounds agree.
#[test]
fn a_live_press_at_intensity_0_goes_on_only_from_a_tile_with_a_note_sounding() {
    let mut engine = holding_block();
    engine.tick().unwrap();
    with_intensity(&mut engine, SILENT);
    let sounding = engine
        .on_input_result(DeviceInput::GridPress { x: 1, y: 1 }, None)
        .unwrap();
    assert!(sounding
        .live_tiles
        .iter()
        .any(|tile| (tile.x, tile.y, tile.kind) == (1, 1, TileTriggerKind::Activate)));
    let silent = engine
        .on_input_result(DeviceInput::GridPress { x: 5, y: 5 }, None)
        .unwrap();
    assert!(silent
        .live_tiles
        .iter()
        .all(|tile| tile.kind != TileTriggerKind::Activate));
}

/// A Sequencer press at intensity 0 lights its tile and plays nothing live; turning Offset back
/// up before the step does not make the step play it, as the press already played.
#[test]
fn a_press_at_intensity_0_is_not_played_again_by_the_next_step() {
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Sequencer,
        ..base_config()
    })
    .unwrap();
    with_intensity(&mut engine, SILENT);
    let press = engine
        .on_input_result(DeviceInput::GridPress { x: 5, y: 5 }, None)
        .unwrap();
    assert!(press.model.tiles[crate::grid_index(5, 5)]);
    assert!(press.live_tiles.is_empty(), "{:?}", press.live_tiles);
    engine
        .on_input_result(DeviceInput::GridRelease { x: 5, y: 5 }, None)
        .unwrap();
    with_intensity(&mut engine, IntensityScale::default());
    assert_eq!(counts(&engine.tick().unwrap()), (0, 0));
}
