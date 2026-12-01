//! Note stamps: Note Mapping's Stamp mode, painted from the grid with Assign; a stamped tile plays
//! its note at its level, an unstamped tile plays nothing, live, stepped, scanned or recorded.

use super::key_model::{keys_layers, tile};
use super::midi_note_in::{audio, playing_looper, recorded_events, send_note};
use super::scan_events::{scan_runner, set_actions, step};
use super::*;
use crate::native_runner::led_color::LedColor;
use crate::native_runner::note_stamps::NoteStamp;
use crate::native_runner::{NoteMode, StampLevel};

const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

fn toast(runner: &NativeRunner) -> String {
    runner.display.toast.as_ref().unwrap().message.clone()
}

fn rgb(color: LedColor) -> Value {
    let mut bytes = Vec::new();
    color.append_rgb(&mut bytes);
    json!({ "r": bytes[0], "g": bytes[1], "b": bytes[2] })
}

fn led(runner: &NativeRunner, x: usize, y: usize) -> Value {
    led_tiles(&runner.snapshot().unwrap())[display_index(x, y)].clone()
}

/// Puts layer 0 in Stamp mode and sets Tile Note to `note` and Tile Level `level` steps from Base
/// on their rows, as turning them would.
fn pick_stamp(runner: &mut NativeRunner, note: u8, level: i8) {
    if runner.layers[0].link.note_stamps.mode == NoteMode::Scale {
        runner.edit_menu_key("layers.0.link.pitch.mode", 1).unwrap();
    }
    let stamp = runner.layers[0].link.note_stamps.selected;
    let turns = i8::try_from(i16::from(note) - i16::from(stamp.note)).unwrap();
    if turns != 0 {
        runner
            .edit_menu_key("layers.0.link.pitch.tile.note", turns)
            .unwrap();
    }
    let at = StampLevel::ALL
        .iter()
        .position(|level| *level == stamp.level)
        .unwrap() as i8;
    if level != at {
        runner
            .edit_menu_key("layers.0.link.pitch.tile.level", level - at)
            .unwrap();
    }
    let picked = runner.layers[0].link.note_stamps.selected;
    assert_eq!(
        (picked.note, picked.level),
        (note, StampLevel::ALL[level as usize])
    );
}

/// Opens Note Mapping > Assign with Main.
fn open_assign(runner: &mut NativeRunner) {
    assert!(runner.menu.focus_item_key("layers.0.link.pitch.assign"));
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
}

fn back(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "button_a", "pressed": true }));
    device_input(runner, json!({ "type": "button_a", "pressed": false }));
}

fn stamp_at(runner: &NativeRunner, x: usize, y: usize) -> Option<(u8, StampLevel)> {
    runner.layers[0].link.note_stamps.tiles[y * GRID_WIDTH + x]
        .map(|stamp| (stamp.note, stamp.level))
}

/// Gives layer 0 these stamps and Stamp mode, as Assign leaves them.
fn set_stamps(runner: &mut NativeRunner, stamps: &[(usize, usize, u8, StampLevel)]) {
    let link = &mut runner.layers[0].link.note_stamps;
    link.mode = NoteMode::Stamp;
    for &(x, y, note, level) in stamps {
        link.tiles[y * GRID_WIDTH + x] = Some(NoteStamp { note, level });
    }
    runner.refresh_active_mapping_config();
}

#[test]
fn stamp_mode_shows_its_own_rows_and_keeps_the_scale_rows_values() {
    let mut runner = keys_layers(true);
    runner.edit_menu_key("layers.0.link.pitch.root", 2).unwrap();
    let root = runner.menu.value_for_key("layers.0.link.pitch.root");
    runner.edit_menu_key("layers.0.link.pitch.mode", 1).unwrap();
    assert_eq!(
        runner
            .menu
            .value_for_key("layers.0.link.pitch.mode")
            .as_deref(),
        Some("stamp")
    );
    for key in ["lowestNote", "scale", "root", "outOfRange"] {
        let key = format!("layers.0.link.pitch.{key}");
        assert!(!runner.menu.focus_item_key(&key), "{key} hides");
    }
    for key in ["tile.note", "tile.level", "velocityLevels.low", "assign"] {
        let key = format!("layers.0.link.pitch.{key}");
        assert!(runner.menu.focus_item_key(&key), "{key} shows");
    }
    assert!(runner.menu.focus_item_key("layers.0.link.pitch.tile.note"));
    let snapshot = runner.menu.snapshot();
    let row = snapshot.rows[snapshot.selected_row.unwrap()]
        .clone()
        .unwrap();
    assert_eq!(
        (row.label.as_str(), row.value.as_str()),
        ("Tile Note", "C4 (60)")
    );
    runner
        .edit_menu_key("layers.0.link.pitch.mode", -1)
        .unwrap();
    assert!(!runner.menu.focus_item_key("layers.0.link.pitch.tile.note"));
    assert_eq!(runner.menu.value_for_key("layers.0.link.pitch.root"), root);
}

#[test]
fn assign_stamps_tiles_rows_and_columns_and_the_same_stamp_clears() {
    let mut runner = keys_layers(true);
    pick_stamp(&mut runner, 61, 1);
    open_assign(&mut runner);
    assert_eq!(toast(&runner), "L1: press tiles to stamp");
    let high = Some((61, StampLevel::High));

    grid_tap(&mut runner, 2, 3);
    assert_eq!(stamp_at(&runner, 2, 3), high);
    assert_eq!(toast(&runner), "C#4 (61) High");
    grid_tap(&mut runner, 2, 3);
    assert_eq!(stamp_at(&runner, 2, 3), None);
    assert_eq!(toast(&runner), "Cleared");

    held(&mut runner, "button_shift", |runner| grid_tap(runner, 4, 1));
    assert!((0..GRID_WIDTH).all(|x| stamp_at(&runner, x, 1) == high));
    assert_eq!(toast(&runner), "row C#4 (61) High");
    held(&mut runner, "button_shift", |runner| grid_tap(runner, 0, 1));
    assert!((0..GRID_WIDTH).all(|x| stamp_at(&runner, x, 1).is_none()));
    assert_eq!(toast(&runner), "Cleared row");

    let column = |runner: &mut NativeRunner| {
        held(runner, "button_shift", |runner| {
            held(runner, "button_fn", |runner| grid_tap(runner, 6, 5));
        });
    };
    column(&mut runner);
    assert!((0..GRID_HEIGHT).all(|y| stamp_at(&runner, 6, y) == high));
    assert_eq!(toast(&runner), "col C#4 (61) High");
    column(&mut runner);
    assert_eq!(toast(&runner), "Cleared col");
    assert!(runner.grid_assign.is_some());
    back(&mut runner);
    assert!(runner.grid_assign.is_none());
}

/// The grid blacks out; tiles of the current Tile Note light by level, other notes dim gray.
#[test]
fn assign_lights_the_current_notes_tiles_by_level_and_other_notes_dim() {
    let mut runner = keys_layers(true);
    pick_stamp(&mut runner, 60, 2);
    open_assign(&mut runner);
    grid_tap(&mut runner, 1, 1);
    pick_stamp(&mut runner, 62, 0);
    grid_tap(&mut runner, 2, 2);
    pick_stamp(&mut runner, 62, 3);
    grid_tap(&mut runner, 3, 3);

    assert_eq!(led(&runner, 1, 1), rgb(LedColor::SYSTEM.dim(3)));
    assert_eq!(led(&runner, 2, 2), rgb(LedColor::SYSTEM));
    assert_eq!(led(&runner, 3, 3), rgb(LedColor::GREEN));
    assert_eq!(led(&runner, 4, 4), rgb(LedColor::BLACK));
    pick_stamp(&mut runner, 60, 2);
    assert_eq!(led(&runner, 1, 1), rgb(LedColor::YELLOW));
}

/// After Assign, a live press plays its tile's note exactly, at the level's velocity or the
/// trigger's for Base, moved by Play Transpose but not by Pitch Steps; an unstamped tile plays
/// nothing.
#[test]
fn a_stamped_tile_plays_its_note_and_level_and_an_unstamped_tile_plays_nothing() {
    let mut runner = keys_layers(true);
    pick_stamp(&mut runner, 61, 1);
    open_assign(&mut runner);
    grid_tap(&mut runner, 2, 3);
    grid_tap(&mut runner, 5, 6);
    pick_stamp(&mut runner, 40, 0);
    grid_tap(&mut runner, 0, 0);
    back(&mut runner);

    let press = |runner: &mut NativeRunner, x: usize, y: usize| {
        let messages = device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
        device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
        routed_events(&messages, false)
            .into_iter()
            .filter_map(|event| match event {
                MusicalEvent::NoteOn { note, velocity, .. } => Some((note, velocity)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(press(&mut runner, 2, 3), [(61, 120)]);
    assert_eq!(press(&mut runner, 5, 6), [(61, 120)]);
    assert_eq!(press(&mut runner, 0, 0), [(40, 96)]);
    assert_eq!(press(&mut runner, 4, 4), []);

    runner.transpose.enabled[0] = true;
    runner.transpose.selected[0] = true;
    runner.transpose.offsets[0] = 2;
    assert_eq!(press(&mut runner, 2, 3), [(63, 120)]);
}

/// A scan plays the stamp of the tile under the line: in poly lanes the dark tile's own stamp
/// ends the note and an unstamped dark tile sends nothing; in mono lanes the dark tile ends the
/// lane's note whatever it is stamped with, or if it is not stamped at all.
#[test]
fn a_scan_plays_the_stamps_of_the_tiles_under_its_line() {
    let lap = |lanes: ScanLanes, dark: Option<u8>| {
        let mut runner = scan_runner("hold", &[1, 4]);
        set_actions(&mut runner, 0, ON_OFF);
        runner.layers[0].link.scan_lanes = lanes;
        let mut stamps = vec![(1, 2, 70, StampLevel::Base)];
        stamps.extend(dark.map(|note| (2, 2, note, StampLevel::Base)));
        set_stamps(&mut runner, &stamps);
        runner.refresh_active_interpretation_profile();
        (0..8).flat_map(|_| step(&mut runner)).collect::<Vec<_>>()
    };
    assert_eq!(lap(ScanLanes::Poly, Some(70)), ["+70", "-70"]);
    assert_eq!(
        lap(ScanLanes::Poly, Some(40)),
        ["+70"],
        "a poly Off releases the dark tile's own note, which nothing holds"
    );
    assert_eq!(lap(ScanLanes::Mono, Some(40)), ["+70", "-70"]);
    assert_eq!(lap(ScanLanes::Poly, None), ["+70"]);
    assert_eq!(lap(ScanLanes::Mono, None), ["+70", "-70"]);
}

/// An unstamped tile's Off carries no pitch: on a scan whose lanes hold no stamped note it leaves
/// routing as nothing at all, so it cannot end a key it never played, here a held note 0.
#[test]
fn an_unstamped_tiles_off_never_leaves_routing_as_a_note_off() {
    for lanes in [ScanLanes::Poly, ScanLanes::Mono] {
        let mut runner = scan_runner("hold", &[1, 4]);
        set_actions(&mut runner, 0, ON_OFF);
        runner.layers[0].link.scan_lanes = lanes;
        set_stamps(&mut runner, &[(6, 6, 50, StampLevel::Base)]);
        runner.refresh_active_interpretation_profile();
        // The first step releases what the switch to stamps moved; the key is held after it.
        step(&mut runner);
        hold_key(&mut runner, 0, 0);
        let lap = (0..16).flat_map(|_| step(&mut runner)).collect::<Vec<_>>();
        assert!(lap.is_empty(), "{lanes:?}: {lap:?}");
        assert_eq!(runner.held_keys.held(0), [0], "{lanes:?}");
    }
}

/// Stamp mode offers its Vel Levels to the binding pickers, and a binding writes what the row
/// shows; Scale mode, which hides them, offers none.
#[test]
fn stamp_mode_offers_its_vel_levels_to_the_binding_pickers() {
    let offered = |runner: &NativeRunner| {
        let mut bindings = Vec::new();
        offered_bindings(&runner.menu.browsable_root(), &mut bindings);
        let mut keys = bindings
            .into_iter()
            .map(|binding| binding.key)
            .filter(|key| key.starts_with("layers.0.link.pitch.velocityLevels."))
            .collect::<Vec<_>>();
        keys.sort();
        keys.dedup();
        keys
    };
    let mut runner = keys_layers(true);
    assert!(offered(&runner).is_empty());
    runner.edit_menu_key("layers.0.link.pitch.mode", 1).unwrap();
    let key = |level: &str| format!("layers.0.link.pitch.velocityLevels.{level}");
    assert_eq!(offered(&runner), [key("high"), key("low"), key("medium")]);
    let mut deltas = std::collections::BTreeMap::new();
    assert!(runner.apply_param_binding_value(&key("medium"), json!(100), &mut deltas));
    assert_eq!(
        runner.layers[0].link.note_stamps.velocity_levels,
        [120, 100, 45]
    );
    runner.rebuild_menu();
    assert_eq!(runner.menu.number_for_key(&key("medium")), Some(100));
    runner
        .edit_menu_key("layers.0.link.pitch.mode", -1)
        .unwrap();
    assert!(offered(&runner).is_empty());
}

/// A Mode switch and a stamp that moves a tile's note release the keys the layer holds at its
/// next event; a new level only changes velocity and releases nothing.
#[test]
fn a_mode_switch_or_a_moved_stamp_releases_the_layers_held_keys() {
    let mut runner = keys_layers(true);
    let on = tile(&mut runner, 0, "grid_press", 0, 2);
    let [on] = &on[..] else { panic!("{on:?}") };
    runner.edit_menu_key("layers.0.link.pitch.mode", 1).unwrap();
    assert_eq!(
        tile(&mut runner, 0, "grid_press", 3, 4),
        [on.replace('+', "-")]
    );

    let mut runner = keys_layers(true);
    set_stamps(&mut runner, &[(0, 2, 60, StampLevel::Base)]);
    assert_eq!(tile(&mut runner, 0, "grid_press", 0, 2), ["+60"]);
    set_stamps(&mut runner, &[(0, 2, 60, StampLevel::High)]);
    assert!(tile(&mut runner, 0, "grid_press", 3, 4).is_empty());
    set_stamps(&mut runner, &[(5, 5, 50, StampLevel::Base)]);
    assert_eq!(tile(&mut runner, 0, "grid_press", 3, 4), ["-60"]);
}

/// A Notes In key sounds at its own pitch; an overdubbing Looper records it on the lowest tile
/// stamped with its note, and does not record a key no tile is stamped with.
#[test]
fn a_looper_records_a_notes_in_key_on_the_lowest_tile_stamped_with_it() {
    let mut runner = playing_looper();
    set_stamps(
        &mut runner,
        &[
            (6, 4, 64, StampLevel::High),
            (2, 1, 64, StampLevel::Low),
            (0, 0, 50, StampLevel::Base),
        ],
    );
    let pressed = send_note(&mut runner, [0x90, 64, 100]);
    send_note(&mut runner, [0x80, 64, 0]);
    assert!(audio(&pressed)
        .iter()
        .any(|event| matches!(event, MusicalEvent::NoteOn { note: 64, .. })));
    assert_eq!(
        recorded_events(&runner, 0),
        [
            json!({ "tile": GRID_WIDTH + 2, "kind": "press" }),
            json!({ "tile": GRID_WIDTH + 2, "kind": "release" }),
        ]
    );

    let mut runner = playing_looper();
    set_stamps(&mut runner, &[(0, 0, 50, StampLevel::Base)]);
    let pressed = send_note(&mut runner, [0x90, 64, 100]);
    assert!(!audio(&pressed).is_empty(), "the key still sounds");
    assert!(recorded_events(&runner, 0).is_empty());
}

#[test]
fn stamps_save_with_the_patch_and_an_older_patch_loads_in_scale_mode() {
    let mut runner = keys_layers(true);
    runner.layers[0].link.note_stamps.velocity_levels = [110, 70, 30];
    runner.layers[0].link.note_stamps.selected = NoteStamp {
        note: 72,
        level: StampLevel::Medium,
    };
    set_stamps(
        &mut runner,
        &[(3, 1, 64, StampLevel::Low), (7, 7, 0, StampLevel::Base)],
    );
    let payload = runner.config_payload();
    let pitch = &payload["runtimeConfig"]["layers"][0]["link"]["pitch"];
    assert_eq!(pitch["mode"], "stamp");
    assert_eq!(
        pitch["noteStamps"][GRID_WIDTH + 3],
        json!({ "note": 64, "level": "low" })
    );
    assert_eq!(pitch["noteStamps"][63], json!({ "note": 0, "level": null }));
    assert_eq!(pitch["noteStamps"][0], Value::Null);
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_config_payload(payload.clone()).unwrap();
    assert_eq!(
        loaded.layers[0].link.note_stamps,
        runner.layers[0].link.note_stamps
    );

    let mut old = payload;
    for layer in old["runtimeConfig"]["layers"].as_array_mut().unwrap() {
        let pitch = layer["link"]["pitch"].as_object_mut().unwrap();
        for key in ["mode", "tileStamp", "velocityLevels", "noteStamps"] {
            pitch.remove(key);
        }
    }
    let old = patch_document(json!({ "runtimeConfig": old["runtimeConfig"].clone() }));
    let upgraded = crate::native_runner::with_added_keys(&old);
    let pitch = &upgraded["runtimeConfig"]["layers"][0]["link"]["pitch"];
    assert_eq!(pitch["mode"], "scale");
    assert_eq!(pitch["noteStamps"], json!(vec![Value::Null; 64]));
    assert_eq!(
        pitch["velocityLevels"],
        json!({ "high": 120, "medium": 85, "low": 45 })
    );
}
