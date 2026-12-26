use super::tests::{input, tap, ticks, with_config};
use super::*;
use serde_json::json;

fn adjust(state: SequencerState, x: usize, y: usize, delta: i8) -> SequencerState {
    input(state, DeviceInput::GridAdjust { x, y, delta })
}

fn leveled() -> SequencerState {
    SequencerState::init(json!({ "levelMode": "low_med_high" })).unwrap()
}

fn intensity(state: &SequencerState, x: usize, y: usize) -> u8 {
    SequencerState::render_model(state).tile_intensity(x, y)
}

#[test]
fn an_unlit_tile_lights_at_the_press_and_a_lit_one_goes_off_at_its_release() {
    let state = input(leveled(), DeviceInput::GridPress { x: 2, y: 3 });
    assert!(state.tiles[grid_index(2, 3)], "lit at the press");
    let state = input(state, DeviceInput::GridRelease { x: 2, y: 3 });
    let held = input(state, DeviceInput::GridPress { x: 2, y: 3 });
    assert!(held.tiles[grid_index(2, 3)], "still lit while held");
    let released = input(held, DeviceInput::GridRelease { x: 2, y: 3 });
    assert!(!released.tiles[grid_index(2, 3)]);
}

#[test]
fn turning_a_held_tile_steps_its_level_and_its_release_keeps_it() {
    let state = tap(leveled(), 1, 1);
    assert_eq!(intensity(&state, 1, 1), 96, "a tap lights at Med");
    let held = input(state, DeviceInput::GridPress { x: 1, y: 1 });
    let high = adjust(held, 1, 1, 1);
    assert_eq!(intensity(&high, 1, 1), 127);
    assert_eq!(intensity(&adjust(high.clone(), 1, 1, 3), 1, 1), 127);
    let kept = input(high, DeviceInput::GridRelease { x: 1, y: 1 });
    assert!(kept.tiles[grid_index(1, 1)], "a turn keeps the tile on");
    assert_eq!(
        SequencerState::render_model(&kept).tile_intensity(1, 1),
        127
    );

    let low = adjust(kept, 1, 1, -2);
    assert_eq!(intensity(&low, 1, 1), 64);
    let off = adjust(low, 1, 1, -1);
    assert!(!off.tiles[grid_index(1, 1)], "below Low the tile goes off");
    let back = adjust(off, 1, 1, 1);
    assert_eq!(
        (back.tiles[grid_index(1, 1)], intensity(&back, 1, 1)),
        (true, 64)
    );
}

#[test]
fn on_off_plays_every_lit_tile_at_the_intensity_row_and_keeps_their_levels() {
    let state = adjust(adjust(tap(leveled(), 4, 2), 4, 2, 1), 5, 2, 0);
    let mut state = tap(state, 6, 2);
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
    let held = input(state.clone(), DeviceInput::GridPress { x: 4, y: 2 });
    let turned = adjust(held, 4, 2, 1);
    assert_eq!(
        turned.levels[grid_index(4, 2)],
        3,
        "a turn changes no level"
    );
    let held = input(state, DeviceInput::GridPress { x: 4, y: 2 });
    let released = input(held, DeviceInput::GridRelease { x: 4, y: 2 });
    assert!(!released.tiles[grid_index(4, 2)], "the tap goes off");

    let mut back = turned;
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
    let state = adjust(tap(tap(leveled(), 0, 0), 7, 7), 0, 0, 1);
    let mut state = state;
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
fn a_page_turn_or_a_claimed_hold_lets_a_held_lit_tile_stay_on() {
    let state = with_config(
        &tap(leveled(), 3, 3),
        json!({ "pagesX": 2, "advanceSteps": 1 }),
    );
    let held = input(state, DeviceInput::GridPress { x: 3, y: 3 });
    let turned = ticks(held, 2);
    assert_eq!(turned.page_x, 2);
    let turned = input(turned, DeviceInput::GridRelease { x: 3, y: 3 });
    let back = ticks(turned, 1);
    assert!(back.tiles[grid_index(3, 3)], "the page turn kept the tile");

    let held = input(tap(leveled(), 3, 3), DeviceInput::GridPress { x: 3, y: 3 });
    let claimed = adjust(held, 3, 3, 0);
    let released = input(claimed, DeviceInput::GridRelease { x: 3, y: 3 });
    assert!(released.tiles[grid_index(3, 3)]);
}

#[test]
fn levels_save_beside_bool_tiles_that_a_bool_only_reader_still_plays() {
    let state = with_config(
        &adjust(tap(leveled(), 2, 2), 2, 2, 1),
        json!({ "pagesX": 2 }),
    );
    let state = adjust(tap(state, 5, 5), 5, 5, -1);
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
    let state = adjust(
        adjust(tap(tap(tap(leveled(), 0, 0), 1, 0), 2, 0), 0, 0, -1),
        2,
        0,
        1,
    );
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

#[test]
fn two_held_lit_tiles_both_go_off_at_their_releases() {
    let state = tap(tap(leveled(), 1, 1), 2, 2);
    let state = input(state, DeviceInput::GridPress { x: 1, y: 1 });
    let state = input(state, DeviceInput::GridPress { x: 2, y: 2 });
    let state = input(state, DeviceInput::GridRelease { x: 1, y: 1 });
    let state = input(state, DeviceInput::GridRelease { x: 2, y: 2 });
    assert!(state.tiles.iter().all(|tile| !tile));
}
