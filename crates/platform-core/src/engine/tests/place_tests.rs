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

/// Sync can put a direct pattern at another step of its cycle between steps; the next step
/// plays each tile's change since: an Off for a tile lit before and dark after the step, an On for
/// one the other way round, and no second strike for a tile lit throughout.
#[test]
fn the_step_after_a_jump_plays_each_tiles_change_since_before_it() {
    for behavior in [NativeBehavior::Euclid, NativeBehavior::Polyrhythm] {
        let mut ended = 0;
        for steps in 1..64 {
            let mut engine = direct_pattern(behavior);
            for _ in 0..steps {
                engine.tick();
            }
            let before = engine.model().tiles;
            engine.start_world_at(1);
            let step = engine.tick();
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
            let tiles = engine.tick().model.tiles;
            (tiles, engine.shown_scan_line().next())
        })
        .collect()
}

/// Sync puts what the layer counts where a layer that ran since Play has it, from anywhere.
#[test]
fn a_layer_stood_at_a_step_goes_on_like_one_that_ran_there() {
    for at in [0, 1, 9, 33] {
        for ((case, mut twin), (_, mut engine)) in
            counting_layers().into_iter().zip(counting_layers())
        {
            for _ in 0..at {
                twin.tick();
            }
            for _ in 0..6 {
                engine.tick();
            }
            engine.start_world_at(at);
            engine.start_line_at(at);
            assert!(
                engine.world_stands_at(at) && engine.line_stands_at(at),
                "{case} at {at}"
            );
            assert_eq!(
                next_steps(&mut engine),
                next_steps(&mut twin),
                "{case} at {at}"
            );
        }
    }
}

/// Every behavior with an Interval counts its steps through it: put at a step it is
/// where one that ran there is, with its tiles as they were.
#[test]
fn every_world_with_an_interval_counts_its_steps() {
    let mut counted = Vec::new();
    for id in crate::list_native_behavior_ids() {
        let behavior = crate::get_native_behavior(id).unwrap();
        let world = behavior.init(Value::Null).unwrap();
        let mut config = serde_json::json!({ "randomCellsPerTick": 1 });
        let rows = world.config_menu();
        let intervals = rows.iter().filter(|row| row.key.ends_with("Interval"));
        let intervals = intervals.map(|row| row.key.clone()).collect::<Vec<_>>();
        if intervals.is_empty() {
            continue;
        }
        for (key, interval) in intervals.iter().zip([6, 9]) {
            config[key] = interval.into();
        }
        let cycle = if intervals.len() > 1 { 18 } else { 6 };
        let engine = || {
            NativeLayerEngine::new(NativeLayerEngineConfig {
                behavior,
                behavior_config: config.clone(),
                ..base_config()
            })
            .unwrap()
        };
        let mut engine = engine();
        for _ in 0..4 {
            engine.tick();
        }
        assert_eq!(engine.state().step_in_cycle(), Some((4, cycle)), "{id}");
        assert!(
            engine.world_stands_at(4 + 2 * cycle) && !engine.world_stands_at(5),
            "{id}"
        );
        let tiles = engine.model().tiles;
        engine.start_world_at(40);
        assert_eq!(engine.state().step_in_cycle(), Some((40, cycle)), "{id}");
        assert_eq!(engine.model().tiles, tiles, "{id}");
        counted.push(*id);
    }
    assert_eq!(counted.len(), 12, "{counted:?}");
}

/// Over a still world the line moves on and plays the tiles as they are; a press still plays.
#[test]
fn a_frozen_world_keeps_its_tiles_while_the_line_plays_them() {
    for (case, mut engine) in counting_layers() {
        engine.tick();
        let tiles = engine.model().tiles;
        for step in 1..9 {
            let played = engine.play_step(None, |_| true);
            assert_eq!(played.model.tiles, tiles, "{case} at {step}");
            if case.ends_with("false") && step > 1 {
                assert!(played.events.is_empty(), "{case}: nothing changes");
            }
        }
    }
}

/// Two pages turned between two steps ring a run on that goes over from one to the other; a page
/// turned away and back plays as if it had stayed.
#[test]
fn a_page_turned_between_steps_rings_a_run_on() {
    let page = |lit: usize| (0..64).map(|tile| tile == lit).collect::<Vec<_>>();
    for still in [false, true] {
        for (turns, ended) in [(vec![2], vec![]), (vec![2, 1], vec![2])] {
            let (_, scanning) = counting_layers().remove(5);
            let mut engine = NativeLayerEngine::from_serialized_state(
                NativeLayerEngineConfig {
                    behavior: scanning.behavior(),
                    interpretation_profile: scanning.interpretation_profile().clone(),
                    ..base_config()
                },
                serde_json::json!({
                    "width": 8, "height": 8, "tiles": page(1), "pagesX": 2,
                    "pages": [
                        { "x": 1, "y": 1, "tiles": page(1) },
                        { "x": 2, "y": 1, "tiles": page(2) },
                    ],
                }),
            )
            .unwrap();
            for _ in 0..2 {
                engine.tick();
            }
            for turn in &turns {
                engine.turn_page((*turn, 1));
            }
            let step = if still {
                engine.play_step(None, |_| true)
            } else {
                engine.tick()
            };
            let case = format!("{turns:?}, still {still}");
            assert!(
                played(&step, TileTriggerKind::Activate).is_empty(),
                "{case}"
            );
            assert_eq!(played(&step, TileTriggerKind::Deactivate), ended, "{case}");
        }
    }
}

/// A scan line reads over a page turn as anywhere else, on both axes, in every direction, on a page
/// turned by Advance or by hand: a run rings on, or plays as Stays On, a tile only the new page has
/// lit is struck and one only the old page had lit ends.
#[test]
fn a_scan_line_reads_on_over_a_page_turn() {
    use crate::ScanDirection::{Forward, PingPong, Reverse};
    for columns in [true, false] {
        for (direction, pass, last, first) in
            [(Forward, 8, 7, 0), (Reverse, 8, 0, 7), (PingPong, 16, 0, 0)]
        {
            for (by_hand, stays) in [(false, false), (false, true), (true, false), (true, true)] {
                let tile = |along: usize, line: usize| {
                    let (x, y) = if columns {
                        (line, along)
                    } else {
                        (along, line)
                    };
                    crate::grid_index(x, y)
                };
                let page = |lit: [usize; 2]| (0..64).map(|t| lit.contains(&t)).collect::<Vec<_>>();
                let old = page([tile(0, last), tile(2, last)]);
                let new = page([tile(0, first), tile(1, first)]);
                let (sections, repeat_mapping) = (None, false);
                let tick = if columns {
                    TickStrategy::ScanColumnActive {
                        sections,
                        direction,
                        repeat_mapping,
                    }
                } else {
                    TickStrategy::ScanRowActive {
                        sections,
                        direction,
                        repeat_mapping,
                    }
                };
                let mut mapping_config = default_mapping_config();
                mapping_config.deactivate.action = TriggerAction::NoteOff;
                if stays {
                    mapping_config.stable.action = TriggerAction::NoteOn;
                }
                let mut config = base_config();
                config.interpretation_profile.state = InterpretationStateProfile {
                    enabled: true,
                    tick,
                };
                let mut engine = NativeLayerEngine::from_serialized_state(
                    NativeLayerEngineConfig {
                        behavior: NativeBehavior::Sequencer,
                        mapping_config,
                        ..config
                    },
                    serde_json::json!({
                        "width": 8, "height": 8, "tiles": old, "pagesX": 2,
                        "advanceSteps": if by_hand { 0 } else { pass },
                        "pages": [
                            { "x": 1, "y": 1, "tiles": old },
                            { "x": 2, "y": 1, "tiles": new },
                        ],
                    }),
                )
                .unwrap();
                for _ in 0..pass {
                    engine.tick();
                }
                if by_hand {
                    engine.turn_page((2, 1));
                }
                let step = engine.tick();
                let case = format!("columns {columns} {direction:?} by hand {by_hand}");
                let run = if stays { vec![tile(0, first)] } else { vec![] };
                assert_eq!(played(&step, TileTriggerKind::Stable), run, "{case}");
                let struck = played(&step, TileTriggerKind::Activate);
                assert_eq!(struck, [tile(1, first)], "{case}");
                let ended = played(&step, TileTriggerKind::Deactivate);
                assert_eq!(ended, [tile(2, first)], "{case}");
            }
        }
    }
}

/// Only a scan line counts its steps: a layer without one leaves the line where it stood.
#[test]
fn only_a_layer_that_scans_moves_its_line() {
    for (case, mut engine) in counting_layers() {
        let scans = engine.interpretation_profile().scans();
        engine.start_line_at(3);
        engine.tick();
        assert_eq!(
            engine.interpretation_tick(),
            3 + usize::from(scans),
            "{case}"
        );
    }
}
