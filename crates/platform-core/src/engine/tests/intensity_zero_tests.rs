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
fn a_scanning_layer_at_intensity_0_ends_no_note_it_never_started() {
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
                    reverse: false,
                    restart_pitch: false,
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
    for _ in 0..2 * GRID_WIDTH {
        assert_eq!(counts(&engine.tick().unwrap()), (0, 0));
    }
}
