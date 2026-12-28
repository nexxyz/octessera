//! At every scan step the engine plays what comparing the tiles under the bar with the bar one
//! step before, position by position, gives, whichever section the bar is in. The expected
//! events here come from that rule alone, walked independently of the engine's scan code.

use super::*;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::ScanDirection;

fn lit(x: usize, y: usize) -> bool {
    (x * 3 + y * 5 + x * y) % 5 < 2
}

/// The tiles under the bar at `tick`, in bar order, from the walk the docs describe: one
/// column (or row) of a section per step, every section in turn, a ping-pong's out and back,
/// the lap wrapping round.
fn bar(tick: usize, rows: bool, sections: usize, direction: ScanDirection) -> Vec<(usize, usize)> {
    let (walk, split) = axes(rows);
    let there = (0..sections).flat_map(|section| (0..walk).map(move |along| (section, along)));
    let lap: Vec<_> = match direction {
        ScanDirection::Forward => there.collect(),
        ScanDirection::Reverse => there.rev().collect(),
        ScanDirection::PingPong => (0..sections)
            .flat_map(|section| {
                (0..walk)
                    .chain((0..walk).rev())
                    .map(move |along| (section, along))
            })
            .collect(),
    };
    let (section, along) = lap[tick % lap.len()];
    let size = split / sections;
    (section * size..section * size + size)
        .map(|across| {
            if rows {
                (across, along)
            } else {
                (along, across)
            }
        })
        .collect()
}

fn strategy(
    rows: bool,
    sections: usize,
    direction: ScanDirection,
    repeat_mapping: bool,
) -> TickStrategy {
    let sections = (sections > 1).then_some(sections);
    if rows {
        TickStrategy::ScanRowActive {
            sections,
            direction,
            repeat_mapping,
        }
    } else {
        TickStrategy::ScanColumnActive {
            sections,
            direction,
            repeat_mapping,
        }
    }
}

fn scanning_engine(tick: TickStrategy) -> NativeLayerEngine {
    let mut mapping_config = default_mapping_config();
    for target in [
        &mut mapping_config.activate,
        &mut mapping_config.stable,
        &mut mapping_config.deactivate,
    ] {
        target.action = TriggerAction::NoteOn;
    }
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Sequencer,
        interpretation_profile: InterpretationProfile {
            id: "scan_sections".into(),
            event: InterpretationEventProfile { enabled: false },
            state: InterpretationStateProfile {
                enabled: true,
                tick,
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 1 },
        },
        mapping_config,
        ..base_config()
    })
    .unwrap();
    for y in 0..GRID_HEIGHT {
        for x in (0..GRID_WIDTH).filter(|x| lit(*x, y)) {
            engine.on_input(DeviceInput::GridPress { x, y }).unwrap();
        }
    }
    engine
}

type Intent = (usize, usize, TileTriggerKind, i32);

/// How far a bar walks along its section, and the size of the axis the sections split: a row
/// scan walks the height and splits the width, a column scan the other way round.
fn axes(rows: bool) -> (usize, usize) {
    if rows {
        (GRID_HEIGHT, GRID_WIDTH)
    } else {
        (GRID_WIDTH, GRID_HEIGHT)
    }
}

/// What the position-by-position rule plays at `tick`, each tile with its mapping's place, its
/// matching tile in the first section when `repeat` is on, and its degree there: X and Y one step
/// each.
fn expected(
    tick: usize,
    rows: bool,
    sections: usize,
    direction: ScanDirection,
    repeat: bool,
) -> Vec<Intent> {
    let size = axes(rows).1 / sections;
    let now = bar(tick, rows, sections, direction);
    let before: Vec<bool> = match tick.checked_sub(1) {
        Some(previous) => bar(previous, rows, sections, direction)
            .into_iter()
            .map(|(x, y)| lit(x, y))
            .collect(),
        None => vec![false; now.len()],
    };
    let mut intents = now
        .into_iter()
        .zip(before)
        .filter_map(|((x, y), was)| {
            let kind = match (was, lit(x, y)) {
                (false, true) => TileTriggerKind::Activate,
                (true, true) => TileTriggerKind::Stable,
                (true, false) => TileTriggerKind::Deactivate,
                (false, false) => return None,
            };
            Some((x, y, kind))
        })
        .collect::<Vec<_>>();
    intents.sort_by_key(|&(x, y, _)| y * GRID_WIDTH + x);
    intents
        .into_iter()
        .map(|(x, y, kind)| {
            let (x, y) = match (repeat, rows) {
                (true, false) => (x, y % size),
                (true, true) => (x % size, y),
                (false, _) => (x, y),
            };
            (x, y, kind, (x + y) as i32)
        })
        .collect()
}

#[test]
fn every_scan_step_section_boundaries_and_lap_wrap_included_follows_the_position_rule() {
    let mut boundary_kinds = Vec::new();
    for rows in [false, true] {
        for direction in ScanDirection::ALL {
            for sections in [1, 2, 4, 8] {
                for repeat in [false, true] {
                    let mut engine = scanning_engine(strategy(rows, sections, direction, repeat));
                    let walk = axes(rows).0;
                    let span = walk * sections;
                    for tick in 0..=4 * span {
                        let played = engine
                            .tick()
                            .unwrap()
                            .mapped_intents
                            .into_iter()
                            .map(|intent| (intent.x, intent.y, intent.kind, intent.degree))
                            .collect::<Vec<_>>();
                        let case = format!(
                            "rows {rows}, {direction:?}, sections {sections}, \
                             repeat {repeat}, tick {tick}"
                        );
                        assert_eq!(
                            played,
                            expected(tick, rows, sections, direction, repeat),
                            "{case}"
                        );
                        if tick > 0 && tick % walk == 0 {
                            boundary_kinds.extend(played.iter().map(|intent| intent.2));
                        }
                    }
                }
            }
        }
    }
    for kind in [
        TileTriggerKind::Activate,
        TileTriggerKind::Stable,
        TileTriggerKind::Deactivate,
    ] {
        assert!(
            boundary_kinds.contains(&kind),
            "{kind:?} fires at some boundary step"
        );
    }
}

/// The tiles under the bar at each of the next `steps` steps.
fn walked(engine: &mut NativeLayerEngine, steps: usize) -> Vec<Vec<usize>> {
    (0..steps)
        .map(|_| {
            engine.tick().unwrap();
            engine.shown_scan_line().collect()
        })
        .collect()
}

/// Turned round on any step, the line stays where it is, then goes on the new way: it reads that
/// place again where that turns it round, as at a ping-pong's ends, and steps on from there where it
/// was going that way already, as one that starts to run out and back is. Turned once more before its
/// next step it goes on as if it never turned.
#[test]
fn a_line_turned_round_goes_on_from_the_place_it_played_last() {
    use ScanDirection::{Forward, PingPong, Reverse};
    for rows in [false, true] {
        for sections in [1, 2, 4, 8] {
            for (from, to) in [
                (Forward, Reverse),
                (Reverse, Forward),
                (Forward, PingPong),
                (Reverse, PingPong),
                (PingPong, Forward),
                (PingPong, Reverse),
            ] {
                let walk = axes(rows).0;
                let lap = 2 * walk * sections;
                for played in 1..=lap {
                    let before = strategy(rows, sections, from, false);
                    let after = strategy(rows, sections, to, false);
                    let mut engine = scanning_engine(before.clone());
                    walked(&mut engine, played);
                    let place = engine.shown_scan_line().collect::<Vec<_>>();
                    engine.turn_scan_line_round(&before, &after);
                    engine.turn_scan_line_round(&after, &before);
                    assert!(engine.line_stands_at(played));
                    engine.turn_scan_line_round(&before, &after);
                    let mut profile = engine.interpretation_profile().clone();
                    profile.state.tick = after;
                    engine.set_interpretation_profile(profile);

                    let case = format!("rows {rows}, {from:?} to {to:?}, {sections}, {played}");
                    assert_eq!(
                        engine.shown_scan_line().collect::<Vec<_>>(),
                        place,
                        "{case}"
                    );
                    let back = match from {
                        Forward => false,
                        Reverse => true,
                        PingPong => (played - 1) % (2 * walk) >= walk,
                    };
                    let tick = (0..lap)
                        .find(|tick| {
                            let tiles = bar(*tick, rows, sections, to);
                            let same = tiles
                                .iter()
                                .map(|(x, y)| y * GRID_WIDTH + x)
                                .eq(place.clone());
                            same && (to != PingPong || (tick % (2 * walk) >= walk) == back)
                        })
                        .unwrap();
                    let turns = match to {
                        Forward => back,
                        Reverse => !back,
                        PingPong => false,
                    };
                    let first = usize::from(!turns);
                    let next = walked(&mut engine, lap);
                    let expected = (first..lap + first)
                        .map(|step| {
                            bar(tick + step, rows, sections, to)
                                .into_iter()
                                .map(|(x, y)| y * GRID_WIDTH + x)
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(next, expected, "{case}");
                }
            }
        }
    }
}

/// A line that runs forward for a pass and then turns round for one plays what a ping-pong does, and
/// stands where it does: with Scan Unit 1/8 that is a bar each way.
#[test]
fn a_pass_forward_and_a_pass_in_reverse_make_a_ping_pong() {
    use ScanDirection::{Forward, PingPong, Reverse};
    for rows in [false, true] {
        let walk = axes(rows).0;
        let turned = strategy(rows, 1, Reverse, false);
        let forward = strategy(rows, 1, Forward, false);
        let mut engine = scanning_engine(forward.clone());
        let mut played = walked(&mut engine, walk);
        engine.turn_scan_line_round(&forward, &turned);
        let mut profile = engine.interpretation_profile().clone();
        profile.state.tick = turned;
        engine.set_interpretation_profile(profile);
        assert!(engine.line_stands_at(walk));
        played.extend(walked(&mut engine, walk));
        let mut ping_pong = scanning_engine(strategy(rows, 1, PingPong, false));
        assert_eq!(played, walked(&mut ping_pong, 2 * walk), "rows {rows}");
        assert!(engine.line_stands_at(2 * walk));
    }
}
