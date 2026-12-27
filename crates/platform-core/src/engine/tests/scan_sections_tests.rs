//! At every scan step the engine plays what comparing the tiles under the bar with the bar one
//! step before, position by position, gives, whichever section the bar is in. The expected
//! events here come from that rule alone, walked independently of the engine's scan code.

use super::*;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};

fn lit(x: usize, y: usize) -> bool {
    (x * 3 + y * 5 + x * y) % 5 < 2
}

/// The tiles under the bar at `tick`, in bar order, from the walk the docs describe: one
/// column (or row) of a section per step, every section in turn, the lap wrapping round.
fn bar(tick: usize, rows: bool, sections: usize, reverse: bool) -> Vec<(usize, usize)> {
    let (walk, split) = axes(rows);
    let span = walk * sections;
    let index = tick % span;
    let index = if reverse { span - 1 - index } else { index };
    let (along, section) = (index % walk, index / walk);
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

fn strategy(rows: bool, sections: usize, reverse: bool, repeat_mapping: bool) -> TickStrategy {
    let sections = (sections > 1).then_some(sections);
    if rows {
        TickStrategy::ScanRowActive {
            sections,
            reverse,
            repeat_mapping,
        }
    } else {
        TickStrategy::ScanColumnActive {
            sections,
            reverse,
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
fn expected(tick: usize, rows: bool, sections: usize, reverse: bool, repeat: bool) -> Vec<Intent> {
    let size = axes(rows).1 / sections;
    let now = bar(tick, rows, sections, reverse);
    let before: Vec<bool> = match tick.checked_sub(1) {
        Some(previous) => bar(previous, rows, sections, reverse)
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
        for reverse in [false, true] {
            for sections in [1, 2, 4, 8] {
                for repeat in [false, true] {
                    let mut engine = scanning_engine(strategy(rows, sections, reverse, repeat));
                    let walk = axes(rows).0;
                    let span = walk * sections;
                    for tick in 0..=2 * span {
                        let played = engine
                            .tick()
                            .unwrap()
                            .mapped_intents
                            .into_iter()
                            .map(|intent| (intent.x, intent.y, intent.kind, intent.degree))
                            .collect::<Vec<_>>();
                        let case = format!(
                            "rows {rows}, reverse {reverse}, sections {sections}, \
                             repeat {repeat}, tick {tick}"
                        );
                        assert_eq!(
                            played,
                            expected(tick, rows, sections, reverse, repeat),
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
