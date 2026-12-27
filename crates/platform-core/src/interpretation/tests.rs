use super::*;

fn snapshot(tiles: &[u8]) -> GridSnapshot {
    GridSnapshot {
        width: 4,
        height: 2,
        tiles: tiles.iter().map(|tile| *tile != 0).collect(),
        trigger_types: None,
    }
}

fn snapshot_with_triggers(tiles: &[u8], trigger_types: Vec<TileTriggerType>) -> GridSnapshot {
    GridSnapshot {
        width: 4,
        height: 2,
        tiles: tiles.iter().map(|tile| *tile != 0).collect(),
        trigger_types: Some(trigger_types),
    }
}

fn profile(tick: TickStrategy) -> InterpretationProfile {
    InterpretationProfile {
        id: "menu_profile".into(),
        event: InterpretationEventProfile { enabled: true },
        state: InterpretationStateProfile {
            enabled: true,
            tick,
        },
        x: AxisStrategy::ScaleStep { step: 1 },
        y: AxisStrategy::ScaleStep { step: 2 },
    }
}

#[test]
fn extracts_transitions() {
    let previous = snapshot(&[0, 1, 0, 0, 1, 1, 0, 0]);
    let next = snapshot(&[1, 1, 0, 0, 0, 1, 1, 0]);
    assert_eq!(
        boolean_transition_candidates(&previous, &next),
        vec![
            (0, 0, TileTriggerKind::Activate),
            (0, 1, TileTriggerKind::Deactivate),
            (2, 1, TileTriggerKind::Activate),
        ]
    );
}

fn rows(sections: Option<usize>, reverse: bool) -> TickStrategy {
    TickStrategy::ScanRowActive {
        sections,
        direction: if reverse {
            crate::ScanDirection::Reverse
        } else {
            crate::ScanDirection::Forward
        },
        repeat_mapping: false,
    }
}

fn bar(tiles: &[u8]) -> Vec<bool> {
    tiles.iter().map(|tile| *tile != 0).collect()
}

/// What a scan plays at `tick` when the bar held `previous` one step before and the grid is
/// `next` now, Hold events included.
fn scan(
    previous: &[u8],
    next: &[u8],
    tick: usize,
    profile: &InterpretationProfile,
) -> Vec<(usize, usize, TileTriggerKind)> {
    interpret_scan_step(&bar(previous), &snapshot(next), tick, profile, true)
        .into_iter()
        .map(|intent| (intent.x, intent.y, intent.kind))
        .collect()
}

#[test]
fn a_scan_compares_each_tile_with_the_tile_the_line_touched_one_step_before() {
    let intents = interpret_scan_step(
        &bar(&[1, 1, 0, 0]),
        &snapshot(&[0, 0, 0, 0, 1, 0, 1, 0]),
        1,
        &profile(rows(None, false)),
        false,
    );
    assert_eq!(
        intents,
        vec![
            TileTriggerIntent {
                x: 1,
                y: 1,
                kind: TileTriggerKind::Deactivate,
                degree: 3,
                intensity: crate::DEFAULT_TILE_INTENSITY,
            },
            TileTriggerIntent {
                x: 2,
                y: 1,
                kind: TileTriggerKind::Activate,
                degree: 4,
                intensity: crate::DEFAULT_TILE_INTENSITY,
            },
        ]
    );
    assert_eq!(
        scan(
            &[1, 1, 0, 0],
            &[0, 0, 0, 0, 1, 0, 1, 0],
            1,
            &profile(rows(None, false))
        ),
        vec![
            (0, 1, TileTriggerKind::Stable),
            (1, 1, TileTriggerKind::Deactivate),
            (2, 1, TileTriggerKind::Activate),
        ]
    );
}

#[test]
fn a_scan_compares_across_the_lap_wrap() {
    assert_eq!(
        scan(
            &[0, 1, 0, 1],
            &[0, 1, 1, 0, 0, 0, 0, 0],
            0,
            &profile(rows(None, false))
        ),
        vec![
            (1, 0, TileTriggerKind::Stable),
            (2, 0, TileTriggerKind::Activate),
            (3, 0, TileTriggerKind::Deactivate),
        ]
    );
}

#[test]
fn a_reverse_scan_starts_on_the_last_row_and_compares_with_the_row_above() {
    assert_eq!(
        scan(
            &[1, 0, 0, 0],
            &[0, 0, 0, 0, 1, 0, 0, 1],
            0,
            &profile(rows(None, true))
        ),
        vec![
            (0, 1, TileTriggerKind::Stable),
            (3, 1, TileTriggerKind::Activate),
        ]
    );
}

/// Two sections of a row scan: the bar at tick 0 is the left half of row 0, and it compares with
/// the bar one step before, the right half of row 1 at the end of the last section's pass.
#[test]
fn a_sectioned_scan_plays_only_its_bar_and_follows_the_last_sections_bar() {
    assert_eq!(
        scan(
            &[1, 1],
            &[1, 1, 1, 1, 0, 0, 0, 0],
            0,
            &profile(rows(Some(2), false))
        ),
        vec![
            (0, 0, TileTriggerKind::Stable),
            (1, 0, TileTriggerKind::Stable),
        ]
    );
    let columns = TickStrategy::ScanColumnActive {
        sections: Some(2),
        direction: crate::ScanDirection::Reverse,
        repeat_mapping: false,
    };
    assert_eq!(
        scan(&[0], &[0, 0, 0, 0, 0, 0, 0, 1], 0, &profile(columns)),
        vec![(3, 1, TileTriggerKind::Activate)]
    );
}

#[test]
fn note_preview_off_leaves_a_scan_every_event() {
    let previewing = profile(rows(None, false));
    let mut silent = previewing.clone();
    silent.event.enabled = false;
    let seen = [1, 1, 0, 0];
    let next = [0, 0, 0, 0, 1, 0, 1, 0];
    assert_eq!(
        scan(&seen, &next, 1, &silent),
        scan(&seen, &next, 1, &previewing)
    );
    assert!(scan(&seen, &next, 1, &silent).len() > 1);
}

#[test]
fn zero_sized_scan_snapshot_is_safe() {
    let empty = GridSnapshot {
        width: 0,
        height: 0,
        tiles: Vec::new(),
        trigger_types: None,
    };
    assert!(interpret_scan_step(
        &[],
        &empty,
        12,
        &profile(TickStrategy::ScanRowActive {
            sections: None,
            direction: crate::ScanDirection::Forward,
            repeat_mapping: false,
        }),
        false,
    )
    .is_empty());
}

#[test]
fn fresh_tick_markers_preserve_nonzero_activation_intents() {
    let previous = snapshot_with_triggers(
        &[1, 0, 0, 0, 0, 0, 0, 0],
        vec![
            TileTriggerType::Activate,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
        ],
    );
    let next = snapshot_with_triggers(
        &[2, 0, 0, 0, 0, 0, 0, 0],
        vec![
            TileTriggerType::Activate,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
            TileTriggerType::None,
        ],
    );

    let intents = interpret_grid_step(
        &previous,
        &next,
        &profile(TickStrategy::WholeGridTransitions),
        false,
    );

    assert_eq!(intents.len(), 1);
    assert_eq!(intents[0].kind, TileTriggerKind::Activate);
}

#[test]
fn repeat_mapping_plays_each_section_at_the_first_ones_degrees() {
    let next = snapshot(&[1, 1, 1, 1, 1, 1, 1, 1]);
    let degrees = |tick: TickStrategy, step: usize| {
        let mut intents = interpret_scan_step(&[false; 4], &next, step, &profile(tick), false)
            .into_iter()
            .filter(|intent| intent.kind == TileTriggerKind::Activate)
            .map(|intent| (intent.x, intent.y, intent.degree))
            .collect::<Vec<_>>();
        intents.sort();
        intents
    };
    let columns = |repeat_mapping| TickStrategy::ScanColumnActive {
        sections: Some(2),
        direction: crate::ScanDirection::Forward,
        repeat_mapping,
    };
    assert_eq!(degrees(columns(false), 5), vec![(1, 1, 3)]);
    assert_eq!(degrees(columns(true), 5), vec![(1, 1, 1)]);

    let rows = |repeat_mapping| TickStrategy::ScanRowActive {
        sections: Some(2),
        direction: crate::ScanDirection::Forward,
        repeat_mapping,
    };
    assert_eq!(degrees(rows(false), 2), vec![(2, 0, 2), (3, 0, 3)]);
    assert_eq!(degrees(rows(true), 2), vec![(2, 0, 0), (3, 0, 1)]);
}
