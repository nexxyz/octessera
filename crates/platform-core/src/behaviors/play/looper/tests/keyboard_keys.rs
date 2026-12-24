use super::*;

/// Two keyboard keys recorded on one tile, as two Sampler keys on its lowest tile: the tile stays
/// down until the last of them is let up.
#[test]
fn a_tile_two_keyboard_keys_hold_stays_down_until_both_are_up() {
    let mut context = phase_context(StepPhase::FirstHalf);
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = LooperState::on_tick(state, &mut context);
    let tile = grid_index(2, 2);
    for (pressed, records) in [(true, true), (true, true), (false, false)] {
        assert_eq!(
            record_outside_tile(
                &mut state,
                tile,
                pressed.then_some(DEFAULT_TILE_INTENSITY),
                StepPhase::FirstHalf
            ),
            records
        );
    }
    assert!(state.tiles[tile], "one key still down");
    state = LooperState::on_tick(state, &mut context);
    assert!(state.tiles[tile], "one key still down a step on");
    assert!(record_outside_tile(
        &mut state,
        tile,
        None,
        StepPhase::FirstHalf
    ));
    assert!(!state.tiles[tile], "both keys up");
}

/// Two keyboard keys pressed on one tile and let up on different steps record one release, at
/// the last key-up, so the replay lights the tile as long as the keys did.
#[test]
fn two_keyboard_keys_on_one_tile_record_their_release_at_the_last_key_up() {
    let mut context = phase_context(StepPhase::FirstHalf);
    let mut state =
        LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = LooperState::on_tick(state, &mut context);
    let tile = grid_index(2, 2);
    for pressed in [true, true] {
        record_outside_tile(
            &mut state,
            tile,
            pressed.then_some(DEFAULT_TILE_INTENSITY),
            StepPhase::FirstHalf,
        );
    }
    state = LooperState::on_tick(state, &mut context);
    record_outside_tile(&mut state, tile, None, StepPhase::FirstHalf);
    state = LooperState::on_tick(state, &mut context);
    record_outside_tile(&mut state, tile, None, StepPhase::FirstHalf);
    state = LooperState::on_tick(state, &mut context);
    let mut replay = Vec::new();
    for _ in 0..4 {
        state = LooperState::on_tick(state, &mut context);
        replay.push(state.tiles[tile]);
    }
    assert_eq!(replay, [true, true, false, false]);
}
