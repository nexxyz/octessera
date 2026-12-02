use super::*;

/// Two keyboard keys recorded on one tile, as two Sampler keys on its lowest tile: the tile stays
/// down until the last of them is let up.
#[test]
fn a_tile_two_keyboard_keys_hold_stays_down_until_both_are_up() {
    let mut context = phase_context(StepPhase::FirstHalf);
    let mut state =
        looper_init(serde_json::json!({ "mode": "overdub", "lengthSteps": 4 })).unwrap();
    state = looper_on_tick(state, &mut context);
    let tile = grid_index(2, 2);
    for pressed in [true, true, false] {
        assert!(record_outside_tile(
            &mut state,
            tile,
            pressed,
            StepPhase::FirstHalf
        ));
    }
    assert!(state.tiles[tile], "one key still down");
    state = looper_on_tick(state, &mut context);
    assert!(state.tiles[tile], "one key still down a step on");
    assert!(record_outside_tile(
        &mut state,
        tile,
        false,
        StepPhase::FirstHalf
    ));
    assert!(!state.tiles[tile], "both keys up");
}
