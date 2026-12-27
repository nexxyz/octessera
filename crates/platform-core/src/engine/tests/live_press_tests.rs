use super::*;

/// With Note Preview off a press plays nothing at once; the next step plays what it changed, so
/// a press that turns a sounding tile off still ends its note. A press left to a scan is the
/// scan's to play, not the next direct step's once Scan turns off.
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
            .tick()
            .unwrap()
            .event_intents
            .into_iter()
            .flatten()
            .map(|intent| (intent.x, intent.y, intent.kind))
            .collect::<Vec<_>>()
    };
    let press = |engine: &mut NativeLayerEngine| {
        let mut live_tiles = engine
            .on_input_result(DeviceInput::GridPress { x: 2, y: 1 })
            .unwrap()
            .live_tiles;
        live_tiles.extend(
            engine
                .on_input_result(DeviceInput::GridRelease { x: 2, y: 1 })
                .unwrap()
                .live_tiles,
        );
        live_tiles
    };
    assert!(press(&mut engine).is_empty());
    assert_eq!(kinds(&mut engine), [(2, 1, TileTriggerKind::Activate)]);
    assert!(press(&mut engine).is_empty());
    assert_eq!(kinds(&mut engine), [(2, 1, TileTriggerKind::Deactivate)]);
    assert!(kinds(&mut engine).is_empty());

    let direct = engine.interpretation_profile.clone();
    assert!(press(&mut engine).is_empty());
    engine.set_interpretation_profile(InterpretationProfile {
        state: InterpretationStateProfile {
            enabled: true,
            tick: TickStrategy::ScanColumnActive {
                sections: None,
                direction: crate::ScanDirection::Forward,
                repeat_mapping: false,
            },
        },
        ..direct.clone()
    });
    for _ in 0..20 {
        engine.tick().unwrap();
    }
    engine.set_interpretation_profile(direct);
    assert!(
        kinds(&mut engine).is_empty(),
        "a press the scan already played is not played again when Scan turns off"
    );
}

/// A behavior that plays a tile live from its step, as this fixture's context does on the
/// behavior's behalf, gets it back as a live tile of the step, down and up as it sent them.
#[test]
fn a_tile_a_behavior_plays_live_at_its_step_comes_back_as_a_live_tile() {
    let mut engine = NativeLayerEngine::new(base_config()).unwrap();
    let played = |engine: &mut NativeLayerEngine, down: bool| {
        let mut context = BehaviorContext::new();
        context.play_tile(4, 1, down);
        context.play_tile(GRID_WIDTH, 0, down);
        engine
            .tick_in(Some(context), |_| true)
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
    assert!(engine.tick().unwrap().live_tiles.is_empty());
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
        engine.set_step_phase(crate::behavior::StepPhase::FirstHalf);
        let mut played = Vec::new();
        for input in [
            DeviceInput::GridPress { x: 3, y: 2 },
            DeviceInput::GridRelease { x: 3, y: 2 },
        ] {
            let result = engine.on_input_result(input).unwrap();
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
