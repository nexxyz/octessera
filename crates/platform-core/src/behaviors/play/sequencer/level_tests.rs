use super::tests::{input, tap, ticks, with_config};
use super::*;
use serde_json::json;

/// Taps the tile `count` times: once lights it at Med, twice at High, three times at Low.
fn taps(state: SequencerState, x: usize, y: usize, count: usize) -> SequencerState {
    (0..count).fold(state, |state, _| tap(state, x, y))
}

fn leveled() -> SequencerState {
    SequencerState::init(json!({ "levelMode": "low_med_high" })).unwrap()
}

fn intensity(state: &SequencerState, x: usize, y: usize) -> u8 {
    SequencerState::render_model(state).tile_intensity(x, y)
}

#[test]
fn each_press_steps_the_tile_and_its_release_changes_nothing() {
    let on_off = SequencerState::init(Value::Null).unwrap();
    let cases: [(SequencerState, &[u8]); 2] = [(leveled(), &[2, 3, 1, 0, 2]), (on_off, &[2, 0, 2])];
    for (mut state, codes) in cases {
        for code in codes {
            state = input(state, DeviceInput::GridPress { x: 2, y: 3 });
            let index = grid_index(2, 3);
            assert_eq!(
                (state.tiles[index], state.levels[index]),
                (*code != 0, *code)
            );
            let released = input(state.clone(), DeviceInput::GridRelease { x: 2, y: 3 });
            assert_eq!(released, state);
        }
    }
}

/// The press is the whole edit, so a page that turns under the finger changes neither page.
#[test]
fn a_page_turn_under_a_finger_leaves_what_the_press_did() {
    let state = with_config(
        &tap(leveled(), 3, 3),
        json!({ "pagesX": 2, "advanceSteps": 1 }),
    );
    let held = input(state, DeviceInput::GridPress { x: 3, y: 3 });
    let turned = ticks(held, 2);
    assert_eq!(turned.page_x, 2);
    let turned = input(turned, DeviceInput::GridRelease { x: 3, y: 3 });
    assert!(!turned.tiles[grid_index(3, 3)]);
    assert_eq!(intensity(&ticks(turned, 1), 3, 3), 127);
}

#[test]
fn on_off_plays_every_lit_tile_at_the_intensity_row_and_keeps_their_levels() {
    let mut state = tap(taps(leveled(), 4, 2, 2), 6, 2);
    assert!(SequencerState::set_setting(
        &mut state,
        "levelMode",
        &json!("on_off")
    ));
    assert!(SequencerState::set_setting(
        &mut state,
        "intensity",
        &json!(40)
    ));
    assert_eq!((intensity(&state, 4, 2), intensity(&state, 6, 2)), (40, 40));
    let off = tap(state.clone(), 4, 2);
    assert!(!off.tiles[grid_index(4, 2)], "High goes straight off");
    let on = tap(off, 4, 2);
    assert_eq!(on.levels[grid_index(4, 2)], levels::MED);

    let mut back = state;
    assert!(SequencerState::set_setting(
        &mut back,
        "levelMode",
        &json!("low_med_high")
    ));
    assert_eq!((intensity(&back, 4, 2), intensity(&back, 6, 2)), (127, 96));
    let saved = SequencerState::save(&back).unwrap();
    assert_eq!(saved["intensity"], 40, "a hidden row saves its value");
    assert_eq!(SequencerState::restore(saved).unwrap(), back);
}

#[test]
fn each_level_row_shows_in_the_mode_it_plays_in() {
    let shown_while = |key: &str| {
        let rows = SequencerState::config_menu();
        rows.iter().find(|row| row.key == key).unwrap().shown_while
    };
    let picked = |option| {
        Some(crate::behavior::ShownWhile::Picked {
            field: "levelMode",
            option,
        })
    };
    assert_eq!(shown_while("levelMode"), None);
    assert_eq!(shown_while("intensity"), picked("on_off"));
    for key in ["levelLow", "levelMed", "levelHigh"] {
        assert_eq!(shown_while(key), picked("low_med_high"));
    }
}

#[test]
fn moving_a_level_row_moves_every_tile_at_that_level() {
    let mut state = tap(taps(leveled(), 0, 0, 2), 7, 7);
    assert!(SequencerState::set_setting(
        &mut state,
        "levelHigh",
        &json!(110)
    ));
    assert_eq!(
        (intensity(&state, 0, 0), intensity(&state, 7, 7)),
        (110, 96)
    );
    assert!(SequencerState::set_setting(
        &mut state,
        "levelMed",
        &json!(0)
    ));
    assert_eq!(
        intensity(&state, 7, 7),
        0,
        "a level row may silence its tiles"
    );
}

#[test]
fn levels_save_beside_bool_tiles_that_a_bool_only_reader_still_plays() {
    let state = with_config(&taps(leveled(), 2, 2, 2), json!({ "pagesX": 2 }));
    let state = taps(state, 5, 5, 3);
    let saved = SequencerState::save(&state).unwrap();
    assert!(saved["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .all(Value::is_boolean));
    let page = &saved["pages"][0];
    assert!(page["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .all(Value::is_boolean));
    assert_eq!(page["levels"][grid_index(2, 2)], 3);
    assert_eq!(page["levels"][grid_index(5, 5)], 1);
    assert_eq!(saved["levelMode"], "low_med_high");
    assert_eq!(SequencerState::restore(saved.clone()).unwrap(), state);

    let bool_only = |tiles: &Value| -> Vec<bool> {
        tiles
            .as_array()
            .unwrap()
            .iter()
            .map(|tile| tile.as_bool().unwrap_or(false))
            .collect()
    };
    assert_eq!(bool_only(&saved["tiles"]), state.tiles);
    assert_eq!(bool_only(&page["tiles"]), state.tiles);
}

#[test]
fn a_save_without_levels_plays_every_lit_tile_at_med() {
    let mut tiles = vec![false; TILE_COUNT];
    tiles[grid_index(1, 0)] = true;
    let state = SequencerState::restore(json!({
        "width": 8,
        "height": 8,
        "tiles": tiles,
        "levelMode": "low_med_high",
        "levels": [9, "x"],
    }))
    .unwrap();
    assert_eq!(state.levels[grid_index(1, 0)], levels::MED);
    assert_eq!(intensity(&state, 1, 0), 96);
    let plain = tap(SequencerState::init(Value::Null).unwrap(), 1, 0);
    let saved = SequencerState::save(&plain).unwrap();
    for key in ["levels"].into_iter().chain(LevelRows::KEYS) {
        assert!(saved.get(key).is_none(), "{key} saves only off its default");
    }
}

#[test]
fn levels_show_in_the_overlay_ramp_colors_none_dark_at_grid_brightness_20() {
    let state = taps(tap(taps(leveled(), 0, 0, 3), 1, 0), 2, 0, 2);
    let colors = SequencerState::render_model(&state).tile_colors.unwrap();
    let shown = [0, 1, 2].map(|x| colors[grid_index(x, 0)]);
    assert_eq!(shown, [[99, 210, 63], [255, 212, 71], [221, 130, 205]]);
    for color in shown {
        let brightest = color
            .iter()
            .map(|channel| u32::from(*channel) * 20 / 100)
            .max();
        assert!(brightest >= Some(40), "{color:?} is too dark at 20 %");
    }
    let plain = tap(SequencerState::init(Value::Null).unwrap(), 0, 0);
    assert!(SequencerState::render_model(&plain).tile_colors.is_none());
}
