use super::*;

const PRESS: DeviceInput = DeviceInput::GridPress { x: 3, y: 2 };
const RELEASE: DeviceInput = DeviceInput::GridRelease { x: 3, y: 2 };

fn engine(behavior: NativeBehavior, behavior_config: Value) -> NativeLayerEngine {
    let mut mapping_config = default_mapping_config();
    mapping_config.stable.action = TriggerAction::NoteOn;
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior,
        behavior_config,
        mapping_config,
        ..base_config()
    })
    .unwrap();
    engine.set_step_phase(StepPhase::FirstHalf);
    engine
}

/// The intensity the press plays its tile at live, None when it plays none.
fn live(engine: &mut NativeLayerEngine, press: Option<u8>) -> Option<u8> {
    let played = engine.on_input_result(PRESS, press).unwrap().live_tiles;
    assert!(played.len() < 2, "{played:?}");
    played.first().map(|tile| {
        assert_eq!(
            (tile.x, tile.y, tile.kind),
            (3, 2, TileTriggerKind::Activate)
        );
        tile.intensity
    })
}

/// The kind and intensity of the pressed tile's note-ons on the next step.
fn step(engine: &mut NativeLayerEngine) -> Vec<(TileTriggerKind, u8)> {
    let played = engine.tick().unwrap().mapped_intents.into_iter();
    played
        .filter(|tile| (tile.x, tile.y) == (3, 2))
        .map(|tile| (tile.kind, tile.intensity))
        .collect()
}

/// A press plays its tile live at its own intensity, whether the behavior plays its presses itself
/// or Note Preview does; a finger's, which has none, at the tile's.
#[test]
fn a_live_press_plays_at_its_intensity_and_a_fingers_at_the_tiles() {
    for behavior in [
        NativeBehavior::Keys,
        NativeBehavior::Looper,
        NativeBehavior::Sequencer,
        NativeBehavior::Life,
        NativeBehavior::Raindrops,
    ] {
        for press in [1, 40, 127] {
            let mut engine = engine(behavior, Value::Null);
            assert_eq!(live(&mut engine, Some(press)), Some(press), "{behavior:?}");
        }
        let mut engine = engine(behavior, Value::Null);
        let played = live(&mut engine, None);
        let tile = engine.model().unwrap().tile_intensity(3, 2);
        assert_eq!(played, Some(tile), "{behavior:?}");
    }
}

/// Keys keeps a press's intensity for the step it waits for; the next press of the tile brings its
/// own.
#[test]
fn a_quantized_press_plays_on_its_step_at_its_intensity() {
    let mut quantized = engine(
        NativeBehavior::Keys,
        serde_json::json!({ "quantize": "step" }),
    );
    for (press, played) in [(Some(40), 40), (None, 96), (Some(120), 120)] {
        assert_eq!(live(&mut quantized, press), None);
        assert_eq!(step(&mut quantized), [(TileTriggerKind::Activate, played)]);
        quantized.on_input_result(RELEASE, None).unwrap();
        assert!(step(&mut quantized).is_empty());
    }
}

/// While a tile is down on Keys, a scan line strikes it at its press's intensity, as Tile On where a
/// run starts and as Stays On along it.
#[test]
fn a_scan_plays_a_tile_held_on_keys_at_its_presss_intensity() {
    for (neighbor, kind) in [
        (false, TileTriggerKind::Activate),
        (true, TileTriggerKind::Stable),
    ] {
        let mut engine = engine(NativeBehavior::Keys, Value::Null);
        let mut profile = engine.interpretation_profile().clone();
        profile.state = InterpretationStateProfile {
            enabled: true,
            tick: TickStrategy::ScanColumnActive {
                sections: None,
                direction: crate::ScanDirection::Forward,
                repeat_mapping: false,
            },
        };
        engine.set_interpretation_profile(profile);
        if neighbor {
            engine
                .on_input_result(DeviceInput::GridPress { x: 2, y: 2 }, Some(100))
                .unwrap();
        }
        assert_eq!(live(&mut engine, Some(40)), Some(40));
        let lap = (0..GRID_WIDTH).flat_map(|_| step(&mut engine));
        assert_eq!(lap.collect::<Vec<_>>(), [(kind, 40)]);
    }
}

/// Presses of one tile that wait for one step strike it once, at the loudest, as on the Looper.
#[test]
fn presses_waiting_for_one_step_play_at_the_loudest() {
    for (first, second) in [(40, 100), (100, 40)] {
        let config = serde_json::json!({ "quantize": "step" });
        let mut engine = engine(NativeBehavior::Keys, config);
        for press in [first, second] {
            engine.on_input_result(PRESS, Some(press)).unwrap();
            engine.on_input_result(RELEASE, None).unwrap();
        }
        assert_eq!(step(&mut engine), [(TileTriggerKind::Activate, 100)]);
    }
}

/// A press that plays live, as Quantize goes back to immediate, plays at its own intensity, not at
/// that of one still waiting for the step, which it takes the place of.
#[test]
fn a_live_press_over_one_waiting_plays_at_its_own_intensity() {
    let [mut waiting, mut engine] = ["step", "immediate"].map(|quantize| {
        let config = serde_json::json!({ "quantize": quantize });
        engine(NativeBehavior::Keys, config)
    });
    assert_eq!(live(&mut waiting, Some(120)), None);
    waiting.on_input_result(RELEASE, None).unwrap();
    engine.take_place(waiting);
    assert_eq!(live(&mut engine, Some(20)), Some(20));
    engine.on_input_result(RELEASE, None).unwrap();
    assert_eq!(step(&mut engine), []);
}

/// An overdubbing Looper records a press at its intensity and replays it there.
#[test]
fn the_looper_replays_a_press_at_its_intensity() {
    for (press, replayed) in [(Some(40), 40), (None, 96)] {
        let config = serde_json::json!({ "mode": "overdub", "lengthSteps": 2 });
        let mut engine = engine(NativeBehavior::Looper, config);
        engine.set_step_phase(StepPhase::Stopped);
        engine.on_input_result(PRESS, press).unwrap();
        engine.on_input_result(RELEASE, None).unwrap();
        engine.reset_transport_phase();
        engine.forget_presses_ahead();
        assert_eq!(step(&mut engine), [(TileTriggerKind::Activate, replayed)]);
    }
}

/// A world a press draws in keeps no intensity of it: past the preview the tile plays at its own.
#[test]
fn a_world_plays_a_pressed_tile_at_its_own_intensity_after_the_preview() {
    let mut life = engine(NativeBehavior::Life, serde_json::json!({ "cells": [] }));
    for (x, y) in [(4, 2), (3, 3), (4, 3)] {
        life.on_input_result(DeviceInput::GridPress { x, y }, None)
            .unwrap();
    }
    assert_eq!(live(&mut life, Some(40)), Some(40));
    life.on_input_result(RELEASE, None).unwrap();
    for _ in 0..2 {
        assert_eq!(step(&mut life), [(TileTriggerKind::Stable, 96)]);
    }
}
