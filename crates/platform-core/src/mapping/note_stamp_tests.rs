use super::*;
use crate::interpretation::{TileTriggerIntent, TileTriggerKind};

#[test]
fn stamped_tiles_play_their_note_and_velocity_and_unstamped_tiles_play_nothing() {
    use crate::{
        AxisStrategy, InterpretationEventProfile, InterpretationStateProfile, TickStrategy,
    };
    let mut stamps = vec![None; GRID_WIDTH * GRID_HEIGHT];
    stamps[1] = Some(StampedNote {
        note: 61,
        velocity: Some(120),
    });
    stamps[9] = Some(StampedNote {
        note: 40,
        velocity: None,
    });
    stamps[12] = Some(StampedNote {
        note: 61,
        velocity: None,
    });
    let config = MappingConfig {
        note_stamps: Some(stamps.into()),
        ..default_mapping_config()
    };
    let intent = |x: usize, y: usize, kind| TileTriggerIntent {
        x,
        y,
        kind,
        degree: 5,
        intensity: crate::DEFAULT_TILE_INTENSITY,
    };
    let mapped = map_intents_to_musical_events(
        &[
            intent(1, 0, TileTriggerKind::Activate),
            intent(2, 0, TileTriggerKind::Activate),
            intent(1, 1, TileTriggerKind::Activate),
            intent(1, 1, TileTriggerKind::Deactivate),
        ],
        &config,
    );
    assert_eq!(
        mapped.events,
        [
            MusicalEvent::NoteOn {
                channel: 0,
                note: 61,
                velocity: 120,
                duration_ms: None
            },
            MusicalEvent::NoteOn {
                channel: 0,
                note: 40,
                velocity: 96,
                duration_ms: None
            },
            MusicalEvent::NoteOff {
                channel: 0,
                note: 40
            },
        ]
    );
    assert_eq!(mapped.event_intents.len(), 3);
    assert!(mapped.unstamped_offs.is_empty());
    let unstamped = [
        intent(2, 0, TileTriggerKind::Activate),
        intent(2, 0, TileTriggerKind::Deactivate),
    ];
    let mapped = map_intents_to_musical_events(&unstamped, &config);
    assert!(mapped.events.is_empty(), "{:?}", mapped.events);
    assert_eq!(
        mapped.unstamped_offs,
        [unstamped[1].clone()],
        "an unstamped tile's Off carries no pitch, only its tile"
    );
    let profile = InterpretationProfile {
        id: "stamps".into(),
        event: InterpretationEventProfile { enabled: true },
        state: InterpretationStateProfile {
            enabled: false,
            tick: TickStrategy::WholeGridTransitions,
        },
        x: AxisStrategy::ScaleStep { step: 1 },
        y: AxisStrategy::ScaleStep { step: 3 },
    };
    assert_eq!(activate_tile_for_note(&profile, &config, 61), Some(1));
    assert_eq!(activate_tile_for_note(&profile, &config, 40), Some(9));
    assert_eq!(activate_tile_for_note(&profile, &config, 60), None);
}
