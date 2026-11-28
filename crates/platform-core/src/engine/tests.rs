use super::*;
use crate::interpretation::{
    AxisStrategy, InterpretationEventProfile, InterpretationStateProfile, TickStrategy,
    TileTriggerIntent, TileTriggerKind,
};
use crate::mapping::{default_mapping_config, TriggerAction};
use crate::transforms::{GlobalSoundConfig, VelocityCurve};

mod finalization_tests;
mod persistence_tests;
mod scan_sections_tests;
mod seeded_random_tests;
mod stable_hold_tests;
mod twinkle_tests;
mod unplayed_presses_tests;

fn base_config() -> NativeLayerEngineConfig {
    NativeLayerEngineConfig {
        behavior: NativeBehavior::None,
        behavior_config: Value::Null,
        interpretation_profile: InterpretationProfile {
            id: "engine_test".into(),
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: false,
                tick: TickStrategy::WholeGridTransitions,
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        mapping_config: default_mapping_config(),
        global_sound: GlobalSoundConfig {
            velocity_scale_pct: 100,
            velocity_curve: VelocityCurve::Linear,
        },
        layer_index: 0,
        random_seed: None,
    }
}

#[test]
fn ticks_life_behavior_end_to_end() {
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Life,
        behavior_config: serde_json::json!({ "cells": [] }),
        interpretation_profile: InterpretationProfile {
            id: "menu_profile".into(),
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: true,
                tick: TickStrategy::WholeGridTransitions,
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        ..base_config()
    })
    .unwrap();

    engine
        .on_input(DeviceInput::GridPress { x: 2, y: 3 }, 120.0)
        .unwrap();
    engine
        .on_input(DeviceInput::GridPress { x: 3, y: 3 }, 120.0)
        .unwrap();
    engine
        .on_input(DeviceInput::GridPress { x: 4, y: 3 }, 120.0)
        .unwrap();

    let tick = engine.tick(120.0).unwrap();
    assert!(tick.model.tiles[crate::grid_index(3, 2)]);
    assert!(!tick.events.is_empty());
}

#[test]
fn cyclic_consecutive_presses_keep_both_activation_intents() {
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Cyclic,
        behavior_config: serde_json::json!({
            "cells": [],
            "states": 4,
            "threshold": 2,
            "range": 1
        }),
        interpretation_profile: InterpretationProfile {
            id: "cyclic_input_events".into(),
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: false,
                tick: TickStrategy::WholeGridTransitions,
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        ..base_config()
    })
    .unwrap();

    let first = engine
        .on_input_with_events(DeviceInput::GridPress { x: 2, y: 3 }, 120.0)
        .unwrap();
    let second = engine
        .on_input_with_events(DeviceInput::GridPress { x: 2, y: 3 }, 120.0)
        .unwrap();

    assert_eq!(first.mapped_intents.len(), 1);
    assert_eq!(second.mapped_intents.len(), 1);
    assert_eq!(first.mapped_intents[0].kind, TileTriggerKind::Activate);
    assert_eq!(second.mapped_intents[0].kind, TileTriggerKind::Activate);
}

/// Page 1 lit at its last column and page 2 at its first: the page turn starts the line afresh,
/// so page 2's downbeat is an On, not a Hold that an On-only row never plays.
#[test]
fn a_sequencer_page_turn_makes_the_new_pages_downbeat_an_on() {
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Sequencer,
        behavior_config: serde_json::json!({ "pagesX": 2, "advanceSteps": 8 }),
        interpretation_profile: InterpretationProfile {
            id: "scan_profile".into(),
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
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        mapping_config: default_mapping_config(),
        ..base_config()
    })
    .unwrap();
    let kinds_at = |engine: &mut NativeLayerEngine| {
        engine
            .tick(120.0)
            .unwrap()
            .mapped_intents
            .into_iter()
            .filter(|intent| (intent.x, intent.y) == (0, 0))
            .map(|intent| intent.kind)
            .collect::<Vec<_>>()
    };
    engine
        .on_input_with_events(DeviceInput::GridPress { x: 7, y: 0 }, 120.0)
        .unwrap();
    for _ in 0..9 {
        kinds_at(&mut engine);
    }
    engine
        .on_input_with_events(DeviceInput::GridPress { x: 0, y: 0 }, 120.0)
        .unwrap();
    for _ in 9..24 {
        kinds_at(&mut engine);
    }
    assert_eq!(kinds_at(&mut engine), [TileTriggerKind::Activate]);
}

/// Page 1 lit at its first column and page 2 dark there: the turn still plays page 1's Off.
#[test]
fn a_sequencer_page_turn_keeps_the_old_pages_off() {
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Sequencer,
        behavior_config: serde_json::json!({ "pagesX": 2, "advanceSteps": 8 }),
        interpretation_profile: InterpretationProfile {
            id: "scan_profile".into(),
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
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        mapping_config: {
            let mut mapping = default_mapping_config();
            mapping.deactivate.action = TriggerAction::NoteOff;
            mapping
        },
        ..base_config()
    })
    .unwrap();
    for x in 0..GRID_WIDTH {
        engine
            .on_input_with_events(DeviceInput::GridPress { x, y: 0 }, 120.0)
            .unwrap();
    }
    for _ in 0..8 {
        engine.tick(120.0).unwrap();
    }
    let turn = engine.tick(120.0).unwrap();
    assert!(
        turn.event_intents
            .iter()
            .flatten()
            .any(|intent| (intent.x, intent.y, intent.kind) == (0, 0, TileTriggerKind::Deactivate)),
        "{:?}",
        turn.event_intents
    );
}

#[test]
fn scan_interpretation_advances_with_engine_ticks() {
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Sequencer,
        behavior_config: Value::Null,
        interpretation_profile: InterpretationProfile {
            id: "scan_profile".into(),
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: true,
                tick: TickStrategy::ScanRowActive {
                    sections: None,
                    reverse: false,
                    restart_pitch: false,
                },
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        mapping_config: default_mapping_config(),
        ..base_config()
    })
    .unwrap();
    let pressed = engine
        .on_input_with_events(DeviceInput::GridPress { x: 0, y: 1 }, 120.0)
        .unwrap();
    assert_eq!(
        pressed.live_tiles.len(),
        1,
        "Note Preview plays a press on a scanning layer live too"
    );
    let kinds = |engine: &mut NativeLayerEngine| {
        engine
            .tick(120.0)
            .unwrap()
            .event_intents
            .into_iter()
            .flatten()
            .map(|intent| (intent.x, intent.y, intent.kind))
            .collect::<Vec<_>>()
    };

    assert!(kinds(&mut engine).is_empty());
    assert_eq!(kinds(&mut engine), [(0, 1, TileTriggerKind::Activate)]);
    assert_eq!(kinds(&mut engine), [(0, 2, TileTriggerKind::Deactivate)]);

    engine.reset_transport_phase();
    assert!(kinds(&mut engine).is_empty());
    assert_eq!(kinds(&mut engine), [(0, 1, TileTriggerKind::Activate)]);
}

#[test]
fn forest_fire_tree_to_burning_and_grid_press_emit_activate_intents() {
    let mut cells = vec![0; crate::grid::GRID_WIDTH * crate::grid::GRID_HEIGHT];
    cells[crate::grid_index(1, 1)] = 2;
    cells[crate::grid_index(2, 1)] = 1;
    cells[crate::grid_index(5, 5)] = 1;
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::ForestFire,
        behavior_config: serde_json::json!({
            "cells": cells,
            "treeDensityPct": 0,
            "reseedThresholdPct": 0,
            "growChancePct": 0,
            "spreadChancePct": 100,
            "lightningChancePerThousand": 0
        }),
        interpretation_profile: InterpretationProfile {
            id: "forest_fire_events".into(),
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: false,
                tick: TickStrategy::WholeGridTransitions,
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        ..base_config()
    })
    .unwrap();

    let tick = engine.tick(120.0).unwrap();
    assert!(tick.mapped_intents.iter().any(|intent| {
        intent.x == 2 && intent.y == 1 && intent.kind == TileTriggerKind::Activate
    }));
    assert!(!tick.events.is_empty());

    let input = engine
        .on_input_with_events(DeviceInput::GridPress { x: 5, y: 5 }, 120.0)
        .unwrap();
    assert_eq!(
        input.mapped_intents,
        vec![TileTriggerIntent {
            x: 5,
            y: 5,
            degree: 15,
            kind: TileTriggerKind::Activate
        }]
    );
    assert_eq!(input.live_tiles, input.mapped_intents);
}

#[test]
fn life_grid_press_still_emits_input_transition_with_trigger_types() {
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Life,
        behavior_config: Value::Null,
        interpretation_profile: InterpretationProfile {
            id: "life_input_events".into(),
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: false,
                tick: TickStrategy::WholeGridTransitions,
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        ..base_config()
    })
    .unwrap();

    let input = engine
        .on_input_with_events(DeviceInput::GridPress { x: 2, y: 3 }, 120.0)
        .unwrap();

    assert_eq!(
        input.mapped_intents,
        vec![TileTriggerIntent {
            x: 2,
            y: 3,
            degree: 8,
            kind: TileTriggerKind::Activate,
        }]
    );
    assert_eq!(input.live_tiles, input.mapped_intents);
}

#[test]
fn life_grid_press_with_legacy_stale_trigger_types_falls_back_to_boolean_transition() {
    let mut trigger_types =
        vec![crate::TileTriggerType::None; crate::grid::GRID_WIDTH * crate::grid::GRID_HEIGHT];
    trigger_types[crate::grid_index(0, 0)] = crate::TileTriggerType::Activate;
    let mut engine = NativeLayerEngine::from_serialized_state(
        NativeLayerEngineConfig {
            behavior: NativeBehavior::Life,
            behavior_config: Value::Null,
            interpretation_profile: InterpretationProfile {
                id: "life_stale_input_events".into(),
                event: InterpretationEventProfile { enabled: true },
                state: InterpretationStateProfile {
                    enabled: false,
                    tick: TickStrategy::WholeGridTransitions,
                },
                x: AxisStrategy::ScaleStep { step: 1 },
                y: AxisStrategy::ScaleStep { step: 2 },
            },
            ..base_config()
        },
        serde_json::json!({
            "cells": vec![false; crate::grid::GRID_WIDTH * crate::grid::GRID_HEIGHT],
            "height": crate::grid::GRID_HEIGHT,
            "width": crate::grid::GRID_WIDTH,
            "triggerTypes": trigger_types,
            "generation": 0,
            "randomCellsPerTick": 0,
            "randomTickInterval": 1,
            "gliderSpawnInterval": 0,
            "spawnStep": 0
        }),
    )
    .unwrap();

    let input = engine
        .on_input_with_events(DeviceInput::GridPress { x: 2, y: 3 }, 120.0)
        .unwrap();

    assert_eq!(
        input.mapped_intents,
        vec![TileTriggerIntent {
            x: 2,
            y: 3,
            degree: 8,
            kind: TileTriggerKind::Activate,
        }]
    );
}

#[test]
fn brain_grid_press_clears_stale_trigger_types_before_interpretation() {
    let mut trigger_types =
        vec![crate::TileTriggerType::None; crate::grid::GRID_WIDTH * crate::grid::GRID_HEIGHT];
    trigger_types[crate::grid_index(0, 0)] = crate::TileTriggerType::Activate;
    let mut engine = NativeLayerEngine::from_serialized_state(
        NativeLayerEngineConfig {
            behavior: NativeBehavior::Brain,
            behavior_config: Value::Null,
            interpretation_profile: InterpretationProfile {
                id: "brain_input_events".into(),
                event: InterpretationEventProfile { enabled: true },
                state: InterpretationStateProfile {
                    enabled: false,
                    tick: TickStrategy::WholeGridTransitions,
                },
                x: AxisStrategy::ScaleStep { step: 1 },
                y: AxisStrategy::ScaleStep { step: 2 },
            },
            ..base_config()
        },
        serde_json::json!({
            "cells": vec![0; crate::grid::GRID_WIDTH * crate::grid::GRID_HEIGHT],
            "triggerTypes": trigger_types,
            "fireThreshold": 2,
            "randomSeedCells": 0,
            "seedInterval": 0,
            "spawnStep": 0
        }),
    )
    .unwrap();

    let input = engine
        .on_input_with_events(DeviceInput::GridPress { x: 4, y: 4 }, 120.0)
        .unwrap();

    assert_eq!(
        input.mapped_intents,
        vec![TileTriggerIntent {
            x: 4,
            y: 4,
            degree: 12,
            kind: TileTriggerKind::Activate,
        }]
    );
    assert_eq!(input.live_tiles, input.mapped_intents);
}

/// With Note Preview off a press plays nothing at once; the next step plays what it changed, so
/// a press that turns a sounding tile off still ends its note.
#[test]
fn a_press_without_note_preview_plays_at_the_next_step() {
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Sequencer,
        interpretation_profile: InterpretationProfile {
            event: InterpretationEventProfile { enabled: false },
            ..base_config().interpretation_profile
        },
        mapping_config: {
            let mut mapping = default_mapping_config();
            mapping.deactivate.action = TriggerAction::NoteOff;
            mapping
        },
        ..base_config()
    })
    .unwrap();
    let kinds = |engine: &mut NativeLayerEngine| {
        engine
            .tick(120.0)
            .unwrap()
            .event_intents
            .into_iter()
            .flatten()
            .map(|intent| (intent.x, intent.y, intent.kind))
            .collect::<Vec<_>>()
    };
    let press = |engine: &mut NativeLayerEngine| {
        engine
            .on_input_with_events(DeviceInput::GridPress { x: 2, y: 1 }, 120.0)
            .unwrap()
            .events
    };
    assert!(press(&mut engine).is_empty());
    assert_eq!(kinds(&mut engine), [(2, 1, TileTriggerKind::Activate)]);
    assert!(press(&mut engine).is_empty());
    assert_eq!(kinds(&mut engine), [(2, 1, TileTriggerKind::Deactivate)]);
    assert!(kinds(&mut engine).is_empty());
}

/// A behavior that plays a tile live from its step, as this fixture's context does on the
/// behavior's behalf, gets it back as a live tile of the step, down and up as it sent them.
#[test]
fn a_tile_a_behavior_plays_live_at_its_step_comes_back_as_a_live_tile() {
    let mut engine = NativeLayerEngine::new(base_config()).unwrap();
    let played = |engine: &mut NativeLayerEngine, down: bool| {
        let mut context = BehaviorContext::new(120.0);
        context.play_tile(4, 1, down);
        context.play_tile(GRID_WIDTH, 0, down);
        engine
            .tick_in(context, |_| true)
            .unwrap()
            .live_tiles
            .into_iter()
            .map(|tile| (tile.x, tile.y, tile.kind))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        played(&mut engine, true),
        [(4, 1, TileTriggerKind::Activate)]
    );
    assert_eq!(
        played(&mut engine, false),
        [(4, 1, TileTriggerKind::Deactivate)]
    );
    assert!(engine.tick(120.0).unwrap().live_tiles.is_empty());
}

/// Keys at immediate quantize and the Looper play every press live, key down at the press and up
/// at its release, whatever Note Preview says; Keys at step quantize waits for the step, and a
/// game never plays a press live.
#[test]
fn keys_and_the_looper_play_their_presses_live_and_a_game_never() {
    for (behavior, config, preview, live) in [
        (NativeBehavior::Keys, Value::Null, false, true),
        (
            NativeBehavior::Keys,
            serde_json::json!({ "quantize": "step" }),
            true,
            false,
        ),
        (NativeBehavior::Looper, Value::Null, false, true),
        (NativeBehavior::Life, Value::Null, true, true),
        (NativeBehavior::Life, Value::Null, false, false),
        (NativeBehavior::Pong, Value::Null, true, false),
    ] {
        let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
            behavior,
            behavior_config: config,
            interpretation_profile: InterpretationProfile {
                event: InterpretationEventProfile { enabled: preview },
                ..base_config().interpretation_profile
            },
            ..base_config()
        })
        .unwrap();
        let mut played = Vec::new();
        for input in [
            DeviceInput::GridPress { x: 3, y: 2 },
            DeviceInput::GridRelease { x: 3, y: 2 },
        ] {
            let result = engine.on_input_with_events(input, 120.0).unwrap();
            played.extend(
                result
                    .live_tiles
                    .iter()
                    .map(|tile| (tile.x, tile.y, tile.kind)),
            );
        }
        let expected = if live {
            vec![
                (3, 2, TileTriggerKind::Activate),
                (3, 2, TileTriggerKind::Deactivate),
            ]
        } else {
            Vec::new()
        };
        assert_eq!(played, expected, "{behavior:?}, Note Preview {preview}");
    }
}
