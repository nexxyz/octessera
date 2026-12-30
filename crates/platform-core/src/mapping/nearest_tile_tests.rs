use super::*;
use crate::interpretation::{
    AxisStrategy, InterpretationEventProfile, InterpretationStateProfile, TickStrategy,
};

fn profile(tick: TickStrategy) -> InterpretationProfile {
    InterpretationProfile {
        id: "nearest".into(),
        event: InterpretationEventProfile { enabled: true },
        state: InterpretationStateProfile {
            enabled: true,
            tick,
        },
        x: AxisStrategy::ScaleStep { step: 1 },
        y: AxisStrategy::ScaleStep { step: 3 },
    }
}

fn whole_grid() -> InterpretationProfile {
    profile(TickStrategy::WholeGridTransitions)
}

/// C major from C4 to C5: tile (x, y) plays its degree x + 3y, and all from degree 7 up play C5.
fn major() -> MappingConfig {
    MappingConfig {
        base_midi_note: 60,
        starting_midi_note: 60,
        max_midi_note: 72,
        range_mode: RangeMode::Clamp,
        scale: vec![0, 2, 4, 5, 7, 9, 11],
        ..default_mapping_config()
    }
}

fn stamped(stamps: &[(usize, u8)]) -> MappingConfig {
    let mut notes = vec![None; GRID_WIDTH * GRID_HEIGHT];
    for (tile, note) in stamps {
        notes[*tile] = Some(*note);
    }
    MappingConfig {
        note_stamps: Some(notes.into()),
        ..major()
    }
}

/// The note the layer plays a press of `tile` as.
fn pressed_note(profile: &InterpretationProfile, config: &MappingConfig, tile: usize) -> u8 {
    let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
    let (mapped_x, mapped_y) = mapping_tile(GRID_WIDTH, GRID_HEIGHT, x, y, &profile.state.tick);
    let intent = TileTriggerIntent {
        x: mapped_x,
        y: mapped_y,
        kind: TileTriggerKind::Activate,
        degree: compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, profile),
        intensity: crate::DEFAULT_TILE_INTENSITY,
    };
    match map_intents_to_musical_events(&[intent], config).events[..] {
        [MusicalEvent::NoteOn { note, .. }] => note,
        ref events => panic!("tile {tile} plays {events:?}"),
    }
}

#[test]
fn a_note_of_the_scale_finds_the_lowest_tile_that_plays_it() {
    let (profile, config) = (whole_grid(), major());
    for (note, tile) in [(60, 0), (62, 1), (64, 2), (65, 3), (71, 6), (72, 7)] {
        let nearest = nearest_tile_for_note(&profile, &config, note);
        assert_eq!(nearest, Some((tile, note)));
        assert_eq!(pressed_note(&profile, &config, tile), note);
    }
}

/// Of every note some tile plays, the lowest tile that plays it, in both ranges.
#[test]
fn a_note_some_tile_plays_finds_the_lowest_of_them() {
    let profile = whole_grid();
    for range_mode in [RangeMode::Clamp, RangeMode::Wrap] {
        let config = MappingConfig {
            range_mode,
            ..default_mapping_config()
        };
        let played = (0..GRID_WIDTH * GRID_HEIGHT)
            .map(|tile| pressed_note(&profile, &config, tile))
            .collect::<Vec<_>>();
        for note in 0..=127 {
            let exact = nearest_tile_for_note(&profile, &config, note)
                .filter(|(_, nearest)| *nearest == note)
                .map(|(tile, _)| tile);
            let first = played.iter().position(|played| *played == note);
            assert_eq!(exact, first, "{range_mode:?} {note}");
        }
    }
}

#[test]
fn a_note_between_two_of_the_scale_goes_to_the_nearer_and_a_tie_to_the_lower() {
    let (profile, mut config) = (whole_grid(), major());
    assert_eq!(
        nearest_tile_for_note(&profile, &config, 61),
        Some((0, 60)),
        "C#4 lies between C4 and D4"
    );
    assert_eq!(nearest_tile_for_note(&profile, &config, 70), Some((5, 69)));
    config.scale = vec![0, 7];
    for (note, nearest) in [(63, 60), (64, 67), (69, 67), (70, 72)] {
        let found = nearest_tile_for_note(&profile, &config, note);
        assert_eq!(found.map(|(_, played)| played), Some(nearest), "{note}");
    }
}

#[test]
fn a_note_outside_what_the_tiles_play_finds_none() {
    let (profile, config) = (whole_grid(), major());
    for (note, found) in [(59, false), (60, true), (72, true), (73, false)] {
        let nearest = nearest_tile_for_note(&profile, &config, note);
        assert_eq!(nearest.is_some(), found, "{note}");
    }
    // The tiles reach only the notes their steps come to, not all of the range.
    let mut narrow = whole_grid();
    narrow.x = AxisStrategy::ScaleStep { step: 0 };
    narrow.y = AxisStrategy::ScaleStep { step: 0 };
    assert_eq!(nearest_tile_for_note(&narrow, &config, 60), Some((0, 60)));
    assert_eq!(nearest_tile_for_note(&narrow, &config, 62), None);
}

#[test]
fn a_stamped_grid_goes_by_its_stamps_alone() {
    let profile = whole_grid();
    let config = stamped(&[(9, 40), (20, 40), (5, 61), (30, 80)]);
    for (note, nearest) in [
        (39, None),
        (40, Some((9, 40))),
        (50, Some((9, 40))),
        (51, Some((5, 61))),
        (60, Some((5, 61))),
        (79, Some((30, 80))),
        (81, None),
    ] {
        let found = nearest_tile_for_note(&profile, &config, note);
        assert_eq!(found, nearest, "{note}");
    }
    assert_eq!(nearest_tile_for_note(&profile, &stamped(&[]), 60), None);
}

#[test]
fn a_tile_plays_unless_the_layer_plays_stamps_and_it_has_none() {
    let profile = whole_grid();
    assert!((0..GRID_WIDTH * GRID_HEIGHT).all(|tile| plays_tile(&profile, &major(), tile)));
    let config = stamped(&[(9, 40)]);
    assert!(plays_tile(&profile, &config, 9));
    assert!(!plays_tile(&profile, &config, 10));
}

/// Under Mapping Repeat every section plays the first one's notes, so a note lies in the first
/// section, and the notes only the other sections would have are out of reach.
#[test]
fn a_repeated_mapping_finds_its_tiles_in_the_first_section() {
    let repeating = profile(TickStrategy::ScanColumnActive {
        sections: Some(4),
        direction: crate::ScanDirection::Forward,
        repeat_mapping: true,
    });
    let config = MappingConfig {
        max_midi_note: 127,
        ..major()
    };
    let highest = (0..GRID_WIDTH * GRID_HEIGHT)
        .map(|tile| pressed_note(&repeating, &config, tile))
        .max()
        .unwrap();
    assert!(highest < 127);
    for note in 60..=highest {
        let (tile, played) = nearest_tile_for_note(&repeating, &config, note).unwrap();
        assert!(tile < 2 * GRID_WIDTH, "{note} on {tile}");
        assert_eq!(pressed_note(&repeating, &config, tile), played);
    }
    assert_eq!(
        nearest_tile_for_note(&repeating, &config, highest + 1),
        None
    );

    let stamps = stamped(&[(3, 50), (3 + 4 * GRID_WIDTH, 90)]);
    assert_eq!(
        nearest_tile_for_note(&repeating, &stamps, 50),
        Some((3, 50))
    );
    assert_eq!(nearest_tile_for_note(&repeating, &stamps, 90), None);
}
