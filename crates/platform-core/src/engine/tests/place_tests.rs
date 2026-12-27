use super::*;

/// A direct pattern layer that plays every On and Off.
fn direct_pattern(behavior: NativeBehavior) -> NativeLayerEngine {
    NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior,
        mapping_config: {
            let mut mapping = default_mapping_config();
            mapping.deactivate.action = TriggerAction::NoteOff;
            mapping
        },
        ..base_config()
    })
    .unwrap()
}

fn played(step: &NativeTickResult, kind: TileTriggerKind) -> Vec<usize> {
    step.event_intents
        .iter()
        .flatten()
        .filter(|intent| intent.kind == kind)
        .map(|intent| intent.y * GRID_WIDTH + intent.x)
        .collect()
}

/// Sync Layer can put a direct pattern at another step of its cycle between steps; the next step
/// plays each tile's change since: an Off for a tile lit before and dark after the step, an On for
/// one the other way round, and no second strike for a tile lit throughout.
#[test]
fn the_step_after_a_jump_plays_each_tiles_change_since_before_it() {
    for behavior in [NativeBehavior::Euclid, NativeBehavior::Polyrhythm] {
        let mut ended = 0;
        for steps in 1..64 {
            let mut engine = direct_pattern(behavior);
            for _ in 0..steps {
                engine.tick().unwrap();
            }
            let before = engine.model().unwrap().tiles;
            engine.stand_at(0);
            let step = engine.tick().unwrap();
            let after = &step.model.tiles;
            let offs = played(&step, TileTriggerKind::Deactivate);
            let ons = played(&step, TileTriggerKind::Activate);
            for tile in 0..before.len() {
                let label = format!("{behavior:?} after {steps} steps, tile {tile}");
                assert_eq!(
                    offs.contains(&tile),
                    before[tile] && !after[tile],
                    "{label}"
                );
                assert_eq!(ons.contains(&tile), !before[tile] && after[tile], "{label}");
                ended += usize::from(before[tile] && !after[tile]);
            }
        }
        assert!(ended > 0, "{behavior:?}: some jump darkens a lit tile");
    }
}

/// A Looper with a loop of 5 steps, a pattern and a Sequencer that turns 3 pages every 4 steps, on
/// layers that do not scan, and one of each that does.
fn counting_layers() -> Vec<(String, NativeLayerEngine)> {
    let tile = |tile: usize, kind: &str| serde_json::json!({ "tile": tile, "kind": kind });
    let page = |lit: usize| (0..64).map(|tile| tile == lit).collect::<Vec<_>>();
    let looper = serde_json::json!({
        "mode": "play", "lengthSteps": 5,
        "steps": [[tile(3, "press")], [], [tile(3, "release")], [tile(9, "press")], [tile(9, "release")]],
    });
    let sequencer = serde_json::json!({
        "width": 8, "height": 8, "tiles": page(0), "pagesX": 3, "advanceSteps": 4,
        "pages": [
            { "x": 1, "y": 1, "tiles": page(0) },
            { "x": 2, "y": 1, "tiles": page(17) },
            { "x": 3, "y": 1, "tiles": page(34) },
        ],
    });
    let mut layers = Vec::new();
    for scans in [false, true] {
        for (behavior, saved) in [
            (NativeBehavior::Looper, Some(&looper)),
            (NativeBehavior::Sequencer, Some(&sequencer)),
            (NativeBehavior::Euclid, None),
            (NativeBehavior::Weave, None),
        ] {
            let mut config = NativeLayerEngineConfig {
                behavior,
                ..base_config()
            };
            if scans {
                config.interpretation_profile.state.enabled = true;
                config.interpretation_profile.state.tick = TickStrategy::ScanColumnActive {
                    sections: None,
                    direction: crate::ScanDirection::Forward,
                    repeat_mapping: false,
                };
            }
            let engine = match saved {
                Some(saved) => NativeLayerEngine::from_serialized_state(config, saved.clone()),
                None => NativeLayerEngine::new(config),
            };
            layers.push((format!("{behavior:?}, scans {scans}"), engine.unwrap()));
        }
    }
    layers
}

/// The tiles and the line of the next steps; a step's notes also depend on what sounded before.
fn next_steps(engine: &mut NativeLayerEngine) -> Vec<(Vec<bool>, Option<usize>)> {
    (0..40)
        .map(|_| {
            let tiles = engine.tick().unwrap().model.tiles;
            (tiles, engine.shown_scan_line().next())
        })
        .collect()
}

/// A layer that stood still, whole or only its world, goes on where one that never did is.
#[test]
fn a_layer_that_missed_steps_catches_up_with_one_that_missed_none() {
    for missed in [1, 3, 7, 26] {
        for before in [1, 6] {
            for freezes in [false, true] {
                for ((case, mut twin), (_, mut engine)) in
                    counting_layers().into_iter().zip(counting_layers())
                {
                    for _ in 0..before {
                        twin.tick().unwrap();
                        engine.tick().unwrap();
                    }
                    for _ in 0..missed {
                        twin.tick().unwrap();
                        engine.miss_step(!freezes, true);
                        if freezes {
                            engine.tick_over_still_world(|_| true).unwrap();
                        }
                    }
                    let case = format!("{case}, {missed} after {before}, freezes {freezes}");
                    assert!(
                        engine.stands_at(before + missed),
                        "{case}: counts the missed"
                    );
                    engine.catch_up(true);
                    assert!(engine.stands_at(before + missed), "{case}: caught up");
                    assert!(!engine.stands_at(before + missed + 1), "{case}");
                    assert_eq!(next_steps(&mut engine), next_steps(&mut twin), "{case}");
                }
            }
        }
    }
}

/// The page a direct Sequencer catches up to plays at the next step what it changed: the page left
/// behind ends its notes and the new one strikes.
#[test]
fn the_step_after_a_catch_up_plays_the_page_it_turned_to() {
    let (_, mut engine) = counting_layers().remove(1);
    let mut mapping = default_mapping_config();
    mapping.deactivate.action = TriggerAction::NoteOff;
    engine.set_mapping_config(mapping);
    for _ in 0..5 {
        engine.tick().unwrap();
    }
    for _ in 0..4 {
        engine.miss_step(false, true);
        engine.tick_over_still_world(|_| true).unwrap();
    }
    engine.catch_up(true);
    let step = engine.tick().unwrap();
    assert_eq!(engine.state().page_in_view(), Some((3, 1)));
    assert_eq!(played(&step, TileTriggerKind::Deactivate), [17]);
    assert_eq!(played(&step, TileTriggerKind::Activate), [34]);
}

/// Sync Layer puts what the layer counts where a layer that ran since Play has it, from anywhere;
/// only a Sequencer's page in view stays.
#[test]
fn a_layer_stood_at_a_step_goes_on_like_one_that_ran_there() {
    for at in [0, 1, 9, 33] {
        for ((case, mut twin), (_, mut engine)) in
            counting_layers().into_iter().zip(counting_layers())
        {
            for _ in 0..at {
                twin.tick().unwrap();
            }
            for _ in 0..6 {
                engine.tick().unwrap();
            }
            engine.stand_at(at);
            assert!(engine.stands_at(at), "{case} at {at}");
            if case.starts_with("Sequencer") {
                let turns = |engine: &mut NativeLayerEngine| {
                    (0..24)
                        .map(|_| {
                            let before = engine.state().page_in_view();
                            engine.tick().unwrap();
                            engine.state().page_in_view() != before
                        })
                        .collect::<Vec<_>>()
                };
                assert_eq!(turns(&mut engine), turns(&mut twin), "{case} at {at}");
            } else {
                assert_eq!(
                    next_steps(&mut engine),
                    next_steps(&mut twin),
                    "{case} at {at}"
                );
            }
        }
    }
}

/// Over a still world the line moves on and plays the tiles as they are; a press still plays.
#[test]
fn a_frozen_world_keeps_its_tiles_while_the_line_plays_them() {
    for (case, mut engine) in counting_layers() {
        engine.tick().unwrap();
        let tiles = engine.model().unwrap().tiles;
        for step in 1..9 {
            let played = engine.tick_over_still_world(|_| true).unwrap();
            assert_eq!(played.model.tiles, tiles, "{case} at {step}");
            assert!(played.live_tiles.is_empty(), "{case}");
            if case.ends_with("false") && step > 1 {
                assert!(played.events.is_empty(), "{case}: nothing changes");
            }
        }
    }
}
