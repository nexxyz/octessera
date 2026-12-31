use crate::behavior::BehaviorContext;
use crate::behaviors::pattern_music::{
    pattern_init, pattern_on_input, pattern_on_tick, pattern_save, set_setting,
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
    started_at(id, 8)
}

fn started_at(id: &str, cycle: u8) -> PatternBehaviorState {
    tick(pattern_init(id, json!({ "cycleLength": cycle })).unwrap())
}

fn ticked(mut state: PatternBehaviorState, ticks: usize) -> PatternBehaviorState {
    for _ in 0..ticks {
        state = tick(state);
    }
    state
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

/// On a page turn a scrolling pattern's edit moves one column left with the pattern, showing on
/// exactly one tile; a lane that runs on across pages brings it back where the lane repeats, on
/// every column a short lane repeats in.
#[test]
fn an_edit_follows_its_lane_across_page_turns() {
    for (id, cycle, x, y, moved) in [
        ("groove", 8, 5, 7, vec![4]),
        ("contour", 8, 3, 6, vec![2]),
        ("weave", 8, 5, 3, vec![4]),
        ("weave", 4, 5, 3, vec![4]),
        ("ostinato", 8, 2, 1, vec![1]),
        ("ostinato", 12, 2, 1, vec![1]),
        ("polyrhythm", 8, 3, 0, vec![0, 5]),
        ("euclid", 8, 1, 0, vec![1]),
    ] {
        let label = format!("{id} cycle {cycle}");
        let plain = started_at(id, cycle);
        let edited = press(plain.clone(), x, y);
        let on = edited.tiles[grid_index(x, y)];
        let ticks = usize::from(cycle);
        let (plain, edited) = (ticked(plain, ticks), ticked(edited, ticks));
        for row in 0..GRID_HEIGHT {
            for column in 0..GRID_WIDTH {
                let index = grid_index(column, row);
                let expected = match row == y && moved.contains(&column) {
                    true => on,
                    false => plain.tiles[index],
                };
                assert_eq!(edited.tiles[index], expected, "{label} ({column}, {row})");
            }
        }
    }
}

/// Motif's melody climbs a row each page, and an edit climbs with it: a melody note pressed out
/// stays out a column left and a row up on the next page.
#[test]
fn a_motif_edit_climbs_with_the_melody() {
    let plain = started("motif");
    let next = ticked(plain.clone(), 8);
    let (x, y) = (1..GRID_WIDTH)
        .flat_map(|x| (0..GRID_HEIGHT - 1).map(move |y| (x, y)))
        .find(|&(x, y)| plain.tiles[grid_index(x, y)] && next.tiles[grid_index(x - 1, y + 1)])
        .unwrap();
    let edited = ticked(press(plain, x, y), 8);
    assert!(!edited.tiles[grid_index(x - 1, y + 1)]);
    assert_only_row_differs(&edited.tiles, &next.tiles, y + 1, false, "motif");
}

/// Canon's leader rows play the melody Variation's delay ahead, and their edits sit on the
/// melody's own steps: a leader note pressed out stays out when a Variation change moves it.
#[test]
fn a_canon_leader_edit_follows_the_melody_delay() {
    let plain = started("canon");
    let (x, y) = (1..GRID_WIDTH)
        .flat_map(|x| (0..GRID_HEIGHT / 2).map(move |y| (x, y)))
        .find(|&(x, y)| plain.tiles[grid_index(x, y)])
        .unwrap();
    let mut edited = press(plain.clone(), x, y);
    let mut moved = plain;
    let variation = json!(edited.variation_pct + 25);
    assert!(set_setting(&mut edited, "variationPct", &variation));
    assert!(set_setting(&mut moved, "variationPct", &variation));
    let (edited, moved) = (tick(edited), tick(moved));
    assert!(moved.tiles[grid_index(x - 1, y)], "the melody moves a step");
    assert!(!edited.tiles[grid_index(x - 1, y)]);
    assert_only_row_differs(&edited.tiles, &moved.tiles, y, false, "canon");
}

/// A new Cycle moves where lane positions repeat, so it clears the edits; setting the same Cycle
/// keeps them.
#[test]
fn a_cycle_change_clears_the_edits() {
    for id in PATTERN_IDS {
        let mut state = press(started(id), 6, 7);
        assert!(set_setting(&mut state, "cycleLength", &json!(8)));
        assert_eq!(state.edits.len(), 1, "{id}");
        assert!(set_setting(&mut state, "cycleLength", &json!(9)));
        assert!(state.edits.is_empty(), "{id}");
    }
}

/// Density and Variation change what the pattern draws on the running world, Pattern starts it
/// over, and either way the edits stay.
#[test]
fn settings_changes_keep_the_edits() {
    for id in PATTERN_IDS {
        let edited = press(started(id), 6, 7);
        let on = edited.tiles[grid_index(6, 7)];
        let mut set = edited.clone();
        assert!(!set_setting(&mut set, "pattern", &json!(99)));
        for (key, value) in [("densityPct", 70), ("variationPct", 10)] {
            assert!(set_setting(&mut set, key, &json!(value)));
        }
        let config = json!({
            "cycleLength": 8, "pattern": edited.seed, "densityPct": 70, "variationPct": 10,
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
        let loaded = pattern_init(id, saved.clone()).unwrap();
        assert_eq!(loaded.edits, edited.edits, "{id}");
        assert_eq!(loaded.tiles, edited.tiles, "{id}");
        assert_eq!(tick(loaded).tiles, tick(edited.clone()).tiles, "{id}");

        let mut old_save = saved;
        old_save.as_object_mut().unwrap().remove("edits");
        assert!(pattern_init(id, old_save).unwrap().edits.is_empty());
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

/// A pattern saved while it stands still, its count gone on or put elsewhere, loads with the step its
/// tiles show, so the first press edits the tile under the finger.
#[test]
fn a_press_on_a_pattern_saved_while_it_stood_still_edits_the_tile_pressed() {
    for id in PATTERN_IDS {
        for (shown, next) in [(5, 5), (5, 6), (5, 23), (22, 16), (9, 0)] {
            let mut still = ticked(started(id), shown);
            crate::behaviors::pattern_music::stand_at(&mut still, next);
            let loaded = pattern_init(id, pattern_save(&still).unwrap()).unwrap();
            assert_eq!(loaded.tiles, still.tiles, "{id}");
            for (x, y) in [(2, 1), (6, 7)] {
                let expected = press(still.clone(), x, y);
                let pressed = press(loaded.clone(), x, y);
                let case = format!("{id} showing {shown}, then {next}, tile {x}, {y}");
                assert_eq!(pressed.edits, expected.edits, "{case}");
                assert_eq!(pressed.tiles, expected.tiles, "{case}");
            }
        }
    }
}

#[test]
fn every_pattern_loads_and_plays_a_step_count_past_any_it_reaches() {
    for id in PATTERN_IDS {
        for cycle in [4, 13, 32] {
            let edits = json!([{ "row": 2, "step": 3, "on": true }]);
            let save = json!({ "phase": u64::MAX, "cycleLength": cycle, "edits": edits });
            let state = ticked(pattern_init(id, save).unwrap(), 3);
            tick(press(state, 6, 7));
        }
    }
}
