use super::*;
use serde_json::json;

pub(super) fn input(state: SequencerState, input: DeviceInput) -> SequencerState {
    SequencerState::on_input(state, input, &mut BehaviorContext::new())
}

/// A press and its release on tile `x`, `y`.
pub(super) fn tap(state: SequencerState, x: usize, y: usize) -> SequencerState {
    let state = input(state, DeviceInput::GridPress { x, y });
    input(state, DeviceInput::GridRelease { x, y })
}

pub(super) fn ticks(mut state: SequencerState, count: usize) -> SequencerState {
    for _ in 0..count {
        state = SequencerState::on_tick(state, &mut BehaviorContext::new());
    }
    state
}

pub(super) fn with_config(state: &SequencerState, config: Value) -> SequencerState {
    let mut value = SequencerState::save(state).unwrap();
    for (key, entry) in config.as_object().unwrap() {
        value[key] = entry.clone();
    }
    SequencerState::restore(value).unwrap()
}

#[test]
fn a_tap_toggles_tile_and_a_single_page_never_turns() {
    let state = SequencerState::init(Value::Null).unwrap();
    let toggled = tap(state, 2, 3);
    assert!(toggled.tiles[grid_index(2, 3)]);
    assert!(!tap(toggled.clone(), 2, 3).tiles[grid_index(2, 3)]);
    let ticked = ticks(toggled.clone(), 20);
    assert_eq!(
        (ticked.tiles, ticked.page_x),
        (toggled.tiles, toggled.page_x)
    );
}

#[test]
fn advance_switched_on_mid_play_turns_on_steps_counted_from_play() {
    let state = with_config(
        &SequencerState::init(Value::Null).unwrap(),
        json!({ "pagesX": 2 }),
    );
    let mut state = ticks(state, 5);
    assert!(SequencerState::set_setting(
        &mut state,
        "advanceSteps",
        &json!(4)
    ));
    let state = ticks(state, 3);
    assert_eq!(state.page_x, 1, "steps 6..8 from Play stay on the page");
    assert_eq!(
        ticks(state, 1).page_x,
        2,
        "step 9 from Play turns, as from Play"
    );
}

#[test]
fn a_pages_edit_on_a_single_page_keeps_the_steps_counted_from_play() {
    let state = ticks(SequencerState::init(Value::Null).unwrap(), 5);
    let mut state = with_config(&state, json!({ "pagesX": 2 }));
    assert!(SequencerState::set_setting(
        &mut state,
        "advanceSteps",
        &json!(4)
    ));
    let state = ticks(state, 3);
    assert_eq!(state.page_x, 1, "steps 6..8 from Play stay on the page");
    assert_eq!(ticks(state, 1).page_x, 2, "step 9 from Play turns");
}

#[test]
fn render_model_matches_ts_behavior_contract() {
    let state = SequencerState::init(Value::Null).unwrap();
    let model = SequencerState::render_model(&state);
    assert_eq!(model.tiles.len(), TILE_COUNT);
}

#[test]
fn saves_from_before_pages_load_as_the_first_page() {
    let mut tiles = vec![false; TILE_COUNT];
    tiles[grid_index(1, 0)] = true;
    let state =
        SequencerState::restore(json!({ "width": 8, "height": 8, "tiles": tiles })).unwrap();
    assert_eq!(
        (state.pages_x, state.pages_y, state.page_x, state.page_y),
        (1, 1, 1, 1)
    );
    assert_eq!(state.tiles, tiles);
    let wider = with_config(&state, json!({ "pagesX": 2, "pageX": 2 }));
    assert!(wider.tiles.iter().all(|tile| !tile), "page 2 starts empty");
    let back = with_config(&wider, json!({ "pageX": 1 }));
    assert_eq!(back.tiles, tiles, "page 1 kept its tiles");
}

#[test]
fn each_page_keeps_its_own_tiles_and_the_view_shows_one() {
    let state = with_config(
        &SequencerState::init(Value::Null).unwrap(),
        json!({ "pagesX": 2, "pagesY": 2 }),
    );
    let state = tap(state, 0, 0);
    let state = with_config(&state, json!({ "pageX": 2, "pageY": 2 }));
    assert!(state.tiles.iter().all(|tile| !tile));
    let state = tap(state, 7, 7);
    assert_eq!((state.page_x, state.page_y), (2, 2));
    let first = with_config(&state, json!({ "pageX": 1, "pageY": 1 }));
    assert!(first.tiles[grid_index(0, 0)] && !first.tiles[grid_index(7, 7)]);
    let narrower = with_config(&state, json!({ "pagesX": 1, "pagesY": 1 }));
    assert_eq!(
        (narrower.page_x, narrower.page_y),
        (1, 1),
        "the view stays on the canvas"
    );
}

#[test]
fn advance_turns_pages_every_n_steps_in_reading_order() {
    let state = with_config(
        &SequencerState::init(Value::Null).unwrap(),
        json!({ "pagesX": 2, "pagesY": 2, "advanceSteps": 4 }),
    );
    let page = |state: &SequencerState| (state.page_x, state.page_y);
    let state = ticks(state, 4);
    assert_eq!(page(&state), (1, 1), "steps 1-4 play the first page");
    let state = ticks(state, 1);
    assert_eq!(page(&state), (2, 1), "step 5 turns the page");
    let state = ticks(state, 4);
    assert_eq!(page(&state), (1, 2), "step 9: up to the next row of pages");
    let state = ticks(state, 8);
    assert_eq!(page(&state), (1, 1), "round to the start");
}

#[test]
fn a_transport_restart_counts_from_the_first_step_again() {
    let state = with_config(
        &SequencerState::init(Value::Null).unwrap(),
        json!({ "pagesX": 2, "advanceSteps": 2 }),
    );
    let mut state = ticks(state, 3);
    assert_eq!(state.page_x, 2);
    state.tick_counter = 0;
    let state = ticks(state, 2);
    assert_eq!(
        state.page_x, 2,
        "no turn within the first two steps after Play"
    );
    assert_eq!(ticks(state, 1).page_x, 1);
}

#[test]
fn config_starts_a_layer_on_its_saved_view() {
    let state =
        SequencerState::init(json!({ "pagesX": 3, "pageX": 2, "advanceSteps": 8 })).unwrap();
    assert_eq!(
        (state.pages_x, state.page_x, state.advance_steps),
        (3, 2, 8)
    );
}

#[test]
fn a_single_page_saves_exactly_as_before_pages() {
    let state = tap(SequencerState::init(Value::Null).unwrap(), 1, 1);
    let saved = SequencerState::save(&state).unwrap();
    assert_eq!(saved.as_object().unwrap().len(), 3, "{saved}");
    assert_eq!(SequencerState::restore(saved).unwrap(), state);
    let paged = with_config(&state, json!({ "pagesX": 2 }));
    assert!(SequencerState::save(&paged).unwrap().get("pages").is_some());
}

#[test]
fn stop_returns_an_advancing_sequencer_to_the_first_page() {
    let state =
        SequencerState::init(json!({ "pagesX": 2, "pagesY": 2, "advanceSteps": 1 })).unwrap();
    let state = tap(state, 1, 1);
    let mut turned = ticks(state.clone(), 3);
    assert_eq!((turned.page_x, turned.page_y), (1, 2));
    SequencerState::reset_transport_phase(&mut turned);
    assert_eq!((turned.page_x, turned.page_y), (1, 1));
    assert_eq!(turned.tiles, state.tiles);
    assert_eq!(turned.tick_counter, 0);

    let mut held = SequencerState::init(json!({ "pagesX": 2, "pageX": 2 })).unwrap();
    SequencerState::reset_transport_phase(&mut held);
    assert_eq!((held.page_x, held.page_y), (2, 1));
}

#[test]
fn a_stored_page_with_too_few_tiles_loads_padded_and_takes_presses() {
    let state = SequencerState::restore(json!({
        "width": 8,
        "height": 8,
        "tiles": [],
        "pagesX": 2,
        "pages": [{ "x": 1, "y": 1, "tiles": [true] }, { "x": 2, "y": 1, "tiles": [] }]
    }))
    .unwrap();
    assert_eq!(state.tiles.len(), TILE_COUNT);
    assert!(state.tiles[0]);
    let pressed = tap(state, 7, 7);
    assert!(pressed.tiles[grid_index(7, 7)]);
    let other = tap(with_config(&pressed, json!({ "pageX": 2 })), 7, 7);
    assert!(other.tiles[grid_index(7, 7)]);
}

#[test]
fn passing_through_one_page_keeps_the_pages_outside_the_canvas() {
    let state = SequencerState::init(json!({ "pagesX": 2 })).unwrap();
    let state = tap(with_config(&state, json!({ "pageX": 2 })), 0, 0);
    let state = with_config(&state, json!({ "pageX": 1 }));
    let state = with_config(&state, json!({ "pagesX": 1 }));
    let state = with_config(&state, json!({ "pagesX": 2 }));
    let state = with_config(&state, json!({ "pageX": 2 }));
    assert!(state.tiles[grid_index(0, 0)], "page 2, 1 kept its tiles");
}
