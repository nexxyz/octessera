//! While Tile On plays no note a press is silent, so the step plays the tile's own event.

use super::*;
use crate::RandomSeed;
use TriggerAction::{None as Nothing, NoteOff, NoteOn};

type Rows = [TriggerAction; 3];

const SILENT_ROWS: [Rows; 6] = [
    [NoteOff, Nothing, NoteOn],
    [NoteOff, NoteOn, NoteOff],
    [NoteOff, NoteOn, NoteOn],
    [Nothing, NoteOn, NoteOff],
    [Nothing, NoteOn, NoteOn],
    [Nothing, Nothing, NoteOn],
];

/// `behavior` playing `rows` for Tile On, Stays On and Tile Off, with no scan.
fn engine(
    (behavior, behavior_config): (NativeBehavior, Value),
    rows: Rows,
    note_preview: bool,
) -> NativeLayerEngine {
    let mut mapping_config = default_mapping_config();
    let [activate, stable, deactivate] = rows;
    mapping_config.activate.action = activate;
    mapping_config.stable.action = stable;
    mapping_config.deactivate.action = deactivate;
    let mut config = base_config();
    config.interpretation_profile.event.enabled = note_preview;
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior,
        behavior_config,
        mapping_config,
        random_seed: Some(RandomSeed::Seeded(7)),
        ..config
    })
    .unwrap();
    engine.set_step_phase(StepPhase::FirstHalf);
    engine
}

fn grid(engine: &mut NativeLayerEngine, down: bool) {
    let (x, y) = (3, 2);
    let input = match down {
        true => DeviceInput::GridPress { x, y },
        false => DeviceInput::GridRelease { x, y },
    };
    engine.on_input_result(input, None).unwrap();
}

/// What the next `steps` steps play: true for a note-on, false for a note-off.
fn steps(engine: &mut NativeLayerEngine, steps: usize) -> Vec<Vec<bool>> {
    let step = |engine: &mut NativeLayerEngine| {
        let played = engine.tick().unwrap().events.into_iter();
        played
            .map(|event| matches!(event, MusicalEvent::NoteOn { .. }))
            .collect()
    };
    (0..steps).map(|_| step(engine)).collect()
}

/// A press that plays nothing takes nothing from the step, so Note Preview changes nothing.
#[test]
fn note_preview_changes_no_step_while_tile_on_plays_no_note() {
    for behavior in [
        NativeBehavior::Sequencer,
        NativeBehavior::Life,
        NativeBehavior::Cyclic,
        NativeBehavior::Raindrops,
        NativeBehavior::Ant,
    ] {
        for rows in SILENT_ROWS {
            let [with, without] = [true, false].map(|note_preview| {
                let mut engine = engine((behavior, Value::Null), rows, note_preview);
                let mut played = Vec::new();
                for (taps, between) in [(1, 2), (1, 3), (2, 1), (1, 1), (3, 2)] {
                    for _ in 0..taps {
                        grid(&mut engine, true);
                        grid(&mut engine, false);
                    }
                    played.extend(steps(&mut engine, between));
                }
                played
            });
            assert_eq!(with, without, "{behavior:?}, {rows:?}");
        }
    }
}

/// Keys and the Looper shape their own events; a press of theirs held over steps is no more played
/// for being silent, and its release is not either. Only the Looper ends the tile's last note when
/// it is pressed again before the step.
#[test]
fn a_silent_press_of_a_playing_behavior_leaves_its_events_to_the_step() {
    let looper = serde_json::json!({ "mode": "play" });
    for (behavior, ended) in [
        ((NativeBehavior::Keys, Value::Null), 0),
        (
            (
                NativeBehavior::Keys,
                serde_json::json!({ "quantize": "step" }),
            ),
            0,
        ),
        ((NativeBehavior::Looper, looper), 1),
    ] {
        let mut engine = engine(behavior.clone(), [NoteOff, Nothing, NoteOn], true);
        for (down, played) in [(true, vec![]), (false, vec![true]), (true, vec![false])] {
            grid(&mut engine, down);
            assert_eq!(
                steps(&mut engine, 2),
                [played, vec![]],
                "{behavior:?}, down {down}"
            );
        }
        grid(&mut engine, false);
        let again = engine
            .on_input_result(DeviceInput::GridPress { x: 3, y: 2 }, None)
            .unwrap();
        assert_eq!(
            again.waiting_offs.len(),
            ended,
            "{behavior:?}, pressed again"
        );
    }
}

/// A Tile Off note still waiting when its Looper tile is pressed again plays once, at the press,
/// also while Tile On plays nothing: the step has nothing left to play, whether the finger stays
/// down over it or not. The finger's own Off comes once it has been down over a step and the tile
/// goes dark.
#[test]
fn a_silent_press_plays_the_off_still_waiting_on_its_tile() {
    let silent = [Vec::<bool>::new()];
    for (mode, held) in [
        ("play", true),
        ("play", false),
        ("overdub", true),
        ("overdub", false),
    ] {
        let config = serde_json::json!({ "mode": mode });
        let mut engine = engine(
            (NativeBehavior::Looper, config),
            [Nothing, Nothing, NoteOn],
            true,
        );
        let darken = |engine: &mut NativeLayerEngine| {
            grid(engine, false);
            let clear = crate::behavior::BehaviorActionInput {
                action_type: "clearLoop".into(),
            };
            engine
                .on_input_result(DeviceInput::BehaviorAction(clear), None)
                .unwrap();
        };
        grid(&mut engine, true);
        assert_eq!(steps(&mut engine, 1), silent);
        darken(&mut engine);
        let press = DeviceInput::GridPress { x: 3, y: 2 };
        let pressed = engine.on_input_result(press, None).unwrap();
        let offs = pressed.waiting_offs.iter();
        let offs: Vec<bool> = offs
            .map(|(event, _)| matches!(event, MusicalEvent::NoteOn { .. }))
            .collect();
        assert_eq!(offs, [true], "{mode}, held {held}");
        if held {
            assert_eq!(steps(&mut engine, 1), silent, "{mode}, over the step");
            darken(&mut engine);
            assert_eq!(steps(&mut engine, 1), [vec![true]], "{mode}, its own Off");
        } else {
            darken(&mut engine);
            assert_eq!(steps(&mut engine, 1), silent, "{mode}, tapped");
        }
    }
}

/// While Tile On plays a note the press has played, so the step does not play it again.
#[test]
fn a_press_that_played_still_covers_the_step() {
    for behavior in [NativeBehavior::Sequencer, NativeBehavior::Keys] {
        let mut engine = engine((behavior, Value::Null), [NoteOn, Nothing, NoteOff], true);
        grid(&mut engine, true);
        let played = steps(&mut engine, 2).concat();
        assert!(played.is_empty(), "{behavior:?}: {played:?}");
    }
}
