use crate::behavior::BehaviorContext;
use crate::behaviors::pattern_music::{
    pattern_init, pattern_on_input, pattern_on_tick, pattern_restore, pattern_save, set_setting,
};
use crate::behaviors::PatternBehaviorState;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use crate::DeviceInput;
use serde_json::json;

const PATTERN_IDS: &[&str] = &[
    "weave",
    "polyrhythm",
    "breaks",
    "fills",
    "clave",
    "groove",
    "euclid",
    "ostinato",
    "motif",
    "canon",
    "chords",
    "contour",
    "cadence",
    "phrase",
];

fn tick(state: PatternBehaviorState) -> PatternBehaviorState {
    pattern_on_tick(state, &mut BehaviorContext::new())
}

fn press(state: PatternBehaviorState, x: usize, y: usize) -> PatternBehaviorState {
    pattern_on_input(
        state,
        DeviceInput::GridPress { x, y },
        &mut BehaviorContext::new(),
    )
}

fn started(id: &str) -> PatternBehaviorState {
    tick(pattern_init(id, json!({ "cycleLength": 8 })).unwrap())
}

/// The edited grid differs from the unedited one only at the pressed row's tiles, each of them
/// showing the press's value.
fn assert_only_row_differs(edited: &[bool], plain: &[bool], y: usize, on: bool, label: &str) {
    for row in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let index = grid_index(x, row);
            if edited[index] != plain[index] {
                assert_eq!(row, y, "{label}: tile ({x}, {row}) changed");
                assert_eq!(edited[index], on, "{label}: tile ({x}, {row})");
            }
        }
    }
}

/// A press flips its tile and the flip stays through the page, for a hit pressed in and for a
/// drawn hit pressed out; pressing again hands the tile back to the pattern.
#[test]
fn a_press_adds_or_removes_a_hit_that_stays_through_the_page() {
    for id in PATTERN_IDS {
        for (x, y) in [(3, 2), (6, 7), (0, 0)] {
            let plain = started(id);
            let on = !plain.tiles[grid_index(x, y)];
            let mut edited = press(plain.clone(), x, y);
            let mut plain = plain;
            assert_eq!(edited.tiles[grid_index(x, y)], on, "{id} ({x}, {y})");
            assert_eq!(edited.seed, plain.seed, "{id} keeps its seed");
            for step in 0..6 {
                plain = tick(plain);
                edited = tick(edited);
                let label = format!("{id} ({x}, {y}) step {step}");
                assert_eq!(edited.tiles[grid_index(x, y)], on, "{label}");
                assert_only_row_differs(&edited.tiles, &plain.tiles, y, on, &label);
            }
            let restored = press(edited, x, y);
            assert_eq!(
                restored.tiles[grid_index(x, y)],
                !on,
                "{id} ({x}, {y}) pressed back"
            );
            if plain.tiles[grid_index(x, y)] != on {
                assert_eq!(restored.tiles, plain.tiles, "{id} ({x}, {y}) pressed back");
                assert!(restored.edits.is_empty(), "{id} ({x}, {y}) pressed back");
            }
        }
    }
}

/// On a page turn a scrolling pattern's edit moves one column left with the pattern; a lane that
/// runs on across pages brings it back where the lane repeats.
#[test]
fn an_edit_follows_its_lane_across_page_turns() {
    for (id, x, y, moved) in [
        ("groove", 5, 7, vec![4]),
        ("contour", 3, 6, vec![2]),
        ("polyrhythm", 3, 0, vec![0, 5]),
        ("euclid", 1, 0, vec![1]),
    ] {
        let mut plain = started(id);
        let mut edited = press(plain.clone(), x, y);
        let on = edited.tiles[grid_index(x, y)];
        for _ in 0..8 {
            plain = tick(plain);
            edited = tick(edited);
        }
        for column in 0..GRID_WIDTH {
            let index = grid_index(column, y);
            if moved.contains(&column) {
                assert_eq!(edited.tiles[index], on, "{id} column {column}");
            }
        }
        assert_only_row_differs(&edited.tiles, &plain.tiles, y, on, id);
        assert!(
            edited.tiles != plain.tiles,
            "{id}: the edit shows on the next page"
        );
    }
}

/// Seed, Density and Variation change what the pattern draws but keep the edits, whether set on
/// the running world or rebuilt from settings that carry them.
#[test]
fn settings_changes_keep_the_edits() {
    for id in PATTERN_IDS {
        let edited = press(started(id), 6, 7);
        let on = edited.tiles[grid_index(6, 7)];
        let mut set = edited.clone();
        for (key, value) in [("pattern", 99), ("densityPct", 70), ("variationPct", 10)] {
            assert!(set_setting(&mut set, key, &json!(value)));
        }
        let config = json!({
            "cycleLength": 8, "pattern": 99, "densityPct": 70, "variationPct": 10,
            "phase": edited.phase, "edits": edited.edits,
        });
        let rebuilt = pattern_init(id, config).unwrap();
        assert_eq!(rebuilt.edits, edited.edits, "{id}");
        assert_eq!(rebuilt.tiles[grid_index(6, 7)], on, "{id} rebuilt");
        assert_eq!(tick(set).tiles, tick(rebuilt).tiles, "{id}");
    }
}

/// Edits save with the behavior's state and load back; a save from before edits loads with none,
/// and settings without edits, as Reset and a behavior pick build from, start clean.
#[test]
fn edits_save_and_load_and_a_rebuild_from_settings_clears_them() {
    for id in PATTERN_IDS {
        let edited = press(press(started(id), 6, 7), 2, 1);
        let saved = pattern_save(&edited).unwrap();
        assert_eq!(saved["edits"].as_array().unwrap().len(), 2, "{id}: {saved}");
        let loaded = pattern_restore(id, saved.clone()).unwrap();
        assert_eq!(loaded.edits, edited.edits, "{id}");
        assert_eq!(loaded.tiles, edited.tiles, "{id}");
        assert_eq!(tick(loaded).tiles, tick(edited.clone()).tiles, "{id}");

        let mut old_save = saved;
        old_save.as_object_mut().unwrap().remove("edits");
        assert!(pattern_restore(id, old_save).unwrap().edits.is_empty());
        let reset = pattern_init(id, json!({ "cycleLength": 8 })).unwrap();
        assert!(reset.edits.is_empty());
        assert!(pattern_save(&reset).unwrap().get("edits").is_none(), "{id}");
    }
}

/// A saved edit list keeps one edit per lane position, in the grid's rows, and skips unreadable
/// items.
#[test]
fn saved_edits_load_one_per_position_and_skip_unreadable_items() {
    let config = json!({
        "edits": [
            { "row": 7, "step": 3, "on": true },
            { "row": 7, "step": 3, "on": false },
            { "row": 8, "step": 1, "on": true },
            { "row": 2, "step": "x", "on": true },
            { "row": 2, "step": 300, "on": true },
            "x",
        ]
    });
    let state = pattern_init("groove", config).unwrap();
    let positions: Vec<_> = state
        .edits
        .iter()
        .map(|edit| (edit.row, edit.step, edit.on))
        .collect();
    assert_eq!(positions, vec![(7, 3, true)]);
}
