use super::*;

/// A Life with Note Preview off, no pitch steps, `stable_action` on its Stable row and a block
/// lit in the lower-left corner.
fn life_with_a_block(stable_action: TriggerAction) -> NativeLayerEngine {
    let mut cells = vec![false; crate::grid::GRID_WIDTH * crate::grid::GRID_HEIGHT];
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        cells[y * crate::grid::GRID_WIDTH + x] = true;
    }
    NativeLayerEngine::from_serialized_state(
        NativeLayerEngineConfig {
            behavior: NativeBehavior::Life,
            interpretation_profile: InterpretationProfile {
                event: InterpretationEventProfile { enabled: false },
                x: AxisStrategy::ScaleStep { step: 0 },
                y: AxisStrategy::ScaleStep { step: 0 },
                ..base_config().interpretation_profile
            },
            mapping_config: {
                let mut mapping = default_mapping_config();
                mapping.stable.action = stable_action;
                mapping.deactivate.action = TriggerAction::NoteOff;
                mapping
            },
            ..base_config()
        },
        serde_json::json!({ "cells": cells, "randomCellsPerTick": 0 }),
    )
    .unwrap()
}

/// Presses `(x, y)` and returns what the next step plays.
fn press_then_step(
    engine: &mut NativeLayerEngine,
    x: usize,
    y: usize,
) -> Vec<(usize, usize, TileTriggerKind)> {
    engine
        .on_input_result(DeviceInput::GridPress { x, y }, None)
        .unwrap();
    engine
        .tick()
        .unwrap()
        .event_intents
        .into_iter()
        .flatten()
        .map(|intent| (intent.x, intent.y, intent.kind))
        .collect()
}

/// A lone tile T lit on the block U's row, which has one key, dies on the next step. T never
/// sounded, so that step plays no Off on the row, which would end U's note while U is still lit.
#[test]
fn a_pressed_tile_that_dies_unheard_plays_no_off() {
    let mut engine = life_with_a_block(TriggerAction::None);
    let played = press_then_step(&mut engine, 5, 0);
    assert!(
        played
            .iter()
            .all(|(_, _, kind)| *kind != TileTriggerKind::Deactivate),
        "{played:?}"
    );
}

/// A block tile pressed dark is born again on the next step: lit throughout, it plays a Stable
/// like the rest of the block, not an On.
#[test]
fn a_pressed_tile_lit_again_by_the_step_plays_a_stable() {
    let mut engine = life_with_a_block(TriggerAction::NoteOn);
    let played = press_then_step(&mut engine, 0, 0);
    assert!(
        played.contains(&(0, 0, TileTriggerKind::Stable)),
        "{played:?}"
    );
    assert!(
        !played.contains(&(0, 0, TileTriggerKind::Activate)),
        "{played:?}"
    );
}

/// With Note Preview on, a lit Life tile tapped twice in one step, dark then lit again, plays only
/// its previews: the Off the first tap left waiting does not play at the second tap.
#[test]
fn a_toggle_tile_tapped_twice_in_a_step_plays_no_off_at_the_second_tap() {
    let mut engine = life_with_a_block(TriggerAction::None);
    let mut previewing = engine.interpretation_profile().clone();
    previewing.event.enabled = true;
    engine.set_interpretation_profile(previewing);
    for _ in 0..2 {
        for input in [
            DeviceInput::GridPress { x: 0, y: 0 },
            DeviceInput::GridRelease { x: 0, y: 0 },
        ] {
            let result = engine.on_input_result(input, None).unwrap();
            assert!(result.waiting_offs.is_empty(), "{:?}", result.waiting_offs);
        }
    }
}

/// A Looper tile a step struck goes dark at Clear Loop while the layer scans. Back on direct
/// steps, a pad's press and release on the tile play live, so the next step plays no Off of its
/// own for it.
#[test]
fn a_tile_struck_before_a_scan_plays_no_second_off_after_it() {
    let direct = base_config().interpretation_profile;
    let tile = crate::grid_index(2, 3);
    let mut engine = NativeLayerEngine::from_serialized_state(
        NativeLayerEngineConfig {
            behavior: NativeBehavior::Looper,
            mapping_config: {
                let mut mapping = default_mapping_config();
                mapping.deactivate.action = TriggerAction::NoteOff;
                mapping
            },
            ..base_config()
        },
        serde_json::json!({
            "mode": "play",
            "lengthSteps": 4,
            "steps": [[{ "tile": tile, "kind": "press" }], [], [{ "tile": tile, "kind": "release" }], []],
        }),
    )
    .unwrap();
    engine.tick().unwrap();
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
    engine
        .on_input_result(
            DeviceInput::BehaviorAction(crate::behavior::BehaviorActionInput {
                action_type: "clearLoop".into(),
            }),
            None,
        )
        .unwrap();
    engine.set_interpretation_profile(direct);
    for input in [
        DeviceInput::GridPress { x: 2, y: 3 },
        DeviceInput::GridRelease { x: 2, y: 3 },
    ] {
        engine.on_input_result(input, None).unwrap();
    }

    let played = engine.tick().unwrap().event_intents;
    assert!(played.iter().flatten().next().is_none(), "{played:?}");
}
