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
/// for being silent, and its release is not either.
#[test]
fn a_silent_press_of_a_playing_behavior_leaves_its_events_to_the_step() {
    let looper = serde_json::json!({ "mode": "play" });
    for behavior in [
        (NativeBehavior::Keys, Value::Null),
        (
            NativeBehavior::Keys,
            serde_json::json!({ "quantize": "step" }),
        ),
        (NativeBehavior::Looper, looper),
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
        assert!(again.waiting_offs.is_empty(), "{behavior:?}, pressed again");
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
