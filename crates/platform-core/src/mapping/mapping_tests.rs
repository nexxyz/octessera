use super::*;
use crate::interpretation::{TileTriggerIntent, TileTriggerKind};
use crate::{expand_note_set, note_set_registry, NOTE_SET_ROOTS};

#[test]
fn maps_note_on_and_note_off() {
    let config = default_mapping_config();
    let result = map_intents_to_musical_events(
        &[
            TileTriggerIntent {
                x: 0,
                y: 0,
                kind: TileTriggerKind::Activate,
                degree: 0,
                intensity: crate::DEFAULT_TILE_INTENSITY,
            },
            TileTriggerIntent {
                x: 1,
                y: 0,
                kind: TileTriggerKind::Deactivate,
                degree: 1,
                intensity: crate::DEFAULT_TILE_INTENSITY,
            },
            TileTriggerIntent {
                x: 2,
                y: 0,
                kind: TileTriggerKind::Stable,
                degree: 2,
                intensity: crate::DEFAULT_TILE_INTENSITY,
            },
        ],
        &config,
    );

    assert_eq!(
        result.events,
        vec![
            MusicalEvent::NoteOn {
                channel: 0,
                note: 24,
                velocity: 96,
                duration_ms: None
            },
            MusicalEvent::NoteOff {
                channel: 0,
                note: 27
            },
        ]
    );
    assert_eq!(result.intents.len(), 1);
}

#[test]
fn major_triad_mapping_uses_lower_note_on_an_exact_tie() {
    let mut config = default_mapping_config();
    config.base_midi_note = 60;
    config.starting_midi_note = 62;
    config.max_midi_note = 67;
    config.scale = expand_note_set("major_triad", "C").unwrap();
    let result = map_intents_to_musical_events(
        &[TileTriggerIntent {
            x: 0,
            y: 0,
            kind: TileTriggerKind::Activate,
            degree: 0,
            intensity: crate::DEFAULT_TILE_INTENSITY,
        }],
        &config,
    );
    assert!(matches!(
        result.events.as_slice(),
        [MusicalEvent::NoteOn { note: 60, .. }]
    ));
}

#[test]
fn c_major_triad_range_cases_are_exact() {
    for (range_mode, max_midi_note, degrees, expected) in [
        (
            RangeMode::Wrap,
            67,
            &[0, 1, 2, 3, -1][..],
            &[60, 64, 67, 60, 67][..],
        ),
        (
            RangeMode::Clamp,
            67,
            &[0, 1, 2, 3, -1][..],
            &[60, 64, 67, 67, 60][..],
        ),
        (
            RangeMode::Wrap,
            64,
            &[0, 1, 2, -1][..],
            &[60, 64, 60, 64][..],
        ),
    ] {
        let mut config = default_mapping_config();
        config.base_midi_note = 60;
        config.starting_midi_note = 62;
        config.max_midi_note = max_midi_note;
        config.range_mode = range_mode;
        config.scale = expand_note_set("major_triad", "C").unwrap();
        let result = map_intents_to_musical_events(
            &degrees
                .iter()
                .map(|degree| TileTriggerIntent {
                    x: 0,
                    y: 0,
                    kind: TileTriggerKind::Activate,
                    degree: *degree,
                    intensity: crate::DEFAULT_TILE_INTENSITY,
                })
                .collect::<Vec<_>>(),
            &config,
        );
        let notes = result
            .events
            .into_iter()
            .map(|event| match event {
                MusicalEvent::NoteOn { note, .. } => i32::from(note),
                _ => panic!("expected note on"),
            })
            .collect::<Vec<_>>();
        assert_eq!(notes, expected);
    }
}

#[test]
fn every_registered_set_and_root_maps_into_its_concrete_pitch_classes() {
    for note_set in note_set_registry() {
        for root in NOTE_SET_ROOTS {
            let mut config = default_mapping_config();
            config.base_midi_note = 24;
            config.starting_midi_note = 60;
            config.max_midi_note = 84;
            config.scale = note_set.pitch_classes(root).unwrap();
            for degree in -32..=32 {
                let result = map_intents_to_musical_events(
                    &[TileTriggerIntent {
                        x: 0,
                        y: 0,
                        kind: TileTriggerKind::Activate,
                        degree,
                        intensity: crate::DEFAULT_TILE_INTENSITY,
                    }],
                    &config,
                );
                let MusicalEvent::NoteOn { note, .. } = result.events[0] else {
                    panic!("expected note on");
                };
                assert!(note_matches_scale(note, &validate_config(&config)));
            }
        }
    }
}

#[test]
fn wraps_notes_into_range() {
    let mut config = default_mapping_config();
    config.base_midi_note = 60;
    config.max_midi_note = 64;
    let result = map_intents_to_musical_events(
        &[TileTriggerIntent {
            x: 0,
            y: 0,
            kind: TileTriggerKind::Activate,
            degree: 9,
            intensity: crate::DEFAULT_TILE_INTENSITY,
        }],
        &config,
    );
    assert_eq!(
        result.events,
        vec![MusicalEvent::NoteOn {
            channel: 0,
            note: 63,
            velocity: 96,
            duration_ms: None
        }]
    );
}

#[test]
fn wrapped_notes_stay_on_scale_when_starting_note_is_off_scale() {
    let mut config = default_mapping_config();
    config.base_midi_note = 61;
    config.max_midi_note = 72;
    config.scale = vec![0, 2, 4, 5, 7, 9, 11];
    config.range_mode = RangeMode::Wrap;

    let result = map_intents_to_musical_events(
        &[TileTriggerIntent {
            x: 0,
            y: 0,
            kind: TileTriggerKind::Activate,
            degree: 64,
            intensity: crate::DEFAULT_TILE_INTENSITY,
        }],
        &config,
    );

    let MusicalEvent::NoteOn { note, .. } = result.events[0] else {
        panic!("expected note on");
    };
    assert!(note_matches_scale(note, &validate_config(&config)));
    assert_ne!(note, 61);
}

#[test]
fn negative_wrapped_notes_stay_on_selected_scale() {
    let mut config = default_mapping_config();
    config.base_midi_note = 60;
    config.starting_midi_note = 64;
    config.max_midi_note = 72;
    config.scale = vec![0, 2, 4, 7, 9];
    config.range_mode = RangeMode::Wrap;

    let result = map_intents_to_musical_events(
        &[TileTriggerIntent {
            x: 0,
            y: 0,
            kind: TileTriggerKind::Activate,
            degree: -3,
            intensity: crate::DEFAULT_TILE_INTENSITY,
        }],
        &config,
    );

    let MusicalEvent::NoteOn { note, .. } = result.events[0] else {
        panic!("expected note on");
    };
    assert!(note_matches_scale(note, &validate_config(&config)));
}

#[test]
fn supports_none_note_off_and_hold_targets() {
    let mut config = default_mapping_config();
    config.stable = TriggerTarget {
        action: TriggerAction::NoteOn,
        channel: 3,
        velocity: 55,
    };
    config.activate.action = TriggerAction::None;
    let result = map_intents_to_musical_events(
        &[
            TileTriggerIntent {
                x: 0,
                y: 0,
                kind: TileTriggerKind::Activate,
                degree: 0,
                intensity: crate::DEFAULT_TILE_INTENSITY,
            },
            TileTriggerIntent {
                x: 1,
                y: 0,
                kind: TileTriggerKind::Stable,
                degree: 1,
                intensity: crate::DEFAULT_TILE_INTENSITY,
            },
            TileTriggerIntent {
                x: 2,
                y: 0,
                kind: TileTriggerKind::Deactivate,
                degree: 2,
                intensity: crate::DEFAULT_TILE_INTENSITY,
            },
        ],
        &config,
    );
    assert_eq!(result.events.len(), 2);
    assert_eq!(
        result.events[0],
        MusicalEvent::NoteOn {
            channel: 3,
            note: 27,
            velocity: 55,
            duration_ms: None
        }
    );
    assert!(matches!(
        result.events[1],
        MusicalEvent::NoteOff { note: 29, .. }
    ));
}

#[test]
fn mapping_config_sanitizes_out_of_range_values_and_empty_scale() {
    let mut config = default_mapping_config();
    config.base_midi_note = -10;
    config.max_midi_note = 200;
    config.scale = vec![];
    config.row_step_degrees = -5;
    config.column_step_degrees = -2;
    config.activate.channel = 99;
    config.activate.velocity = 250;

    let result = map_intents_to_musical_events(
        &[TileTriggerIntent {
            x: 0,
            y: 0,
            kind: TileTriggerKind::Activate,
            degree: 0,
            intensity: crate::DEFAULT_TILE_INTENSITY,
        }],
        &config,
    );

    assert_eq!(
        result.events,
        vec![MusicalEvent::NoteOn {
            channel: 15,
            note: 24,
            velocity: 127,
            duration_ms: None
        }]
    );
}

#[test]
fn range_mode_clamp_and_wrap_differ_for_high_degree() {
    let mut config = default_mapping_config();
    config.base_midi_note = 60;
    config.max_midi_note = 64;
    config.scale = vec![0, 2, 4, 5, 7];
    config.range_mode = RangeMode::Clamp;
    let clamped = map_intents_to_musical_events(
        &[TileTriggerIntent {
            x: 0,
            y: 0,
            kind: TileTriggerKind::Activate,
            degree: 9,
            intensity: crate::DEFAULT_TILE_INTENSITY,
        }],
        &config,
    );
    config.range_mode = RangeMode::Wrap;
    let wrapped = map_intents_to_musical_events(
        &[TileTriggerIntent {
            x: 0,
            y: 0,
            kind: TileTriggerKind::Activate,
            degree: 9,
            intensity: crate::DEFAULT_TILE_INTENSITY,
        }],
        &config,
    );

    assert_ne!(clamped.events, wrapped.events);
    assert_eq!(
        clamped.events[0],
        MusicalEvent::NoteOn {
            channel: 0,
            note: 64,
            velocity: 96,
            duration_ms: None
        }
    );
}

#[test]
fn life_sized_degree_sweep_stays_inside_mapping_range_and_scale() {
    let mut config = default_mapping_config();
    config.base_midi_note = 50;
    config.starting_midi_note = 57;
    config.max_midi_note = 74;
    config.scale = vec![1, 3, 6, 8, 10];
    config.range_mode = RangeMode::Clamp;

    let intents = (-128..=128)
        .map(|degree| TileTriggerIntent {
            x: 0,
            y: 0,
            kind: TileTriggerKind::Activate,
            degree,
            intensity: crate::DEFAULT_TILE_INTENSITY,
        })
        .collect::<Vec<_>>();

    let result = map_intents_to_musical_events(&intents, &config);

    for event in result.events {
        let MusicalEvent::NoteOn { note, .. } = event else {
            panic!("expected note on");
        };
        assert!((50..=74).contains(&i32::from(note)));
        assert!(note_matches_scale(note, &validate_config(&config)));
    }
}

#[test]
fn activate_tile_for_note_finds_the_lowest_tile_that_plays_the_note() {
    use crate::interpretation::{
        AxisStrategy, InterpretationEventProfile, InterpretationProfile,
        InterpretationStateProfile, TickStrategy,
    };
    let profile = InterpretationProfile {
        id: "inverse".into(),
        event: InterpretationEventProfile { enabled: true },
        state: InterpretationStateProfile {
            enabled: false,
            tick: TickStrategy::WholeGridTransitions,
        },
        x: AxisStrategy::ScaleStep { step: 1 },
        y: AxisStrategy::ScaleStep { step: 3 },
    };
    let config = MappingConfig {
        base_midi_note: 60,
        starting_midi_note: 60,
        max_midi_note: 72,
        range_mode: RangeMode::Clamp,
        scale: vec![0, 2, 4, 5, 7, 9, 11],
        ..default_mapping_config()
    };
    let note_at = |x: usize, y: usize| {
        let intent = TileTriggerIntent {
            x,
            y,
            kind: TileTriggerKind::Activate,
            degree: (x + 3 * y) as i32,
            intensity: crate::DEFAULT_TILE_INTENSITY,
        };
        match map_intents_to_musical_events(&[intent], &config).events[0] {
            MusicalEvent::NoteOn { note, .. } => note,
            _ => unreachable!(),
        }
    };

    assert_eq!(
        activate_tile_for_note(&profile, &config, note_at(0, 0)),
        Some(0)
    );
    assert_eq!(note_at(3, 0), note_at(0, 1));
    assert_eq!(
        activate_tile_for_note(&profile, &config, note_at(0, 1)),
        Some(3),
        "the lower of two tiles playing the same note"
    );
    assert_eq!(
        activate_tile_for_note(&profile, &config, 61),
        None,
        "off the scale"
    );
}

#[test]
fn a_tiles_intensity_goes_on_through_amount_and_offset_and_0_turns_its_note_on_off() {
    let intent = |intensity| TileTriggerIntent {
        x: 1,
        y: 0,
        kind: TileTriggerKind::Activate,
        degree: 1,
        intensity,
    };
    let mut config = default_mapping_config();
    config.intensity = IntensityScale {
        amount_pct: 50,
        offset: 10,
    };
    let mapped = map_intents_to_musical_events(&[intent(100), intent(0)], &config);
    assert_eq!(
        mapped
            .event_intents
            .iter()
            .map(|intent| intent.intensity)
            .collect::<Vec<_>>(),
        [60, 10]
    );
    assert!(mapped
        .events
        .iter()
        .all(|event| matches!(event, MusicalEvent::NoteOn { velocity: 96, .. })));
    config.intensity.offset = -60;
    let silenced = map_intents_to_musical_events(&[intent(100)], &config);
    assert_eq!(silenced.event_intents[0].intensity, 0);
    assert!(silenced.intents.is_empty());
    assert!(matches!(
        silenced.events[..],
        [MusicalEvent::NoteOff { channel: 0, .. }]
    ));
}

#[test]
fn the_default_intensity_scale_keeps_every_intensity() {
    let scale = IntensityScale::default();
    for intensity in 0..=127 {
        assert_eq!(scale.level(intensity), intensity);
    }
    let doubled = IntensityScale {
        amount_pct: 200,
        offset: 0,
    };
    assert_eq!(doubled.level(64), 127);
    assert_eq!(doubled.level(40), 80);
}
