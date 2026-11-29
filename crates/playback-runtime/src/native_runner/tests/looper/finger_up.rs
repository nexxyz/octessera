//! A finger-up another layer or a Play page takes still lets the Looper's pad up.

use super::super::super::play_pages::{play_page_at, PlayBank};
use super::taps::hold_looper;
use super::*;

fn fn_grid_tap(runner: &mut NativeRunner, x: usize, y: usize) {
    device_input(runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
    device_input(runner, json!({ "type": "button_fn", "pressed": false }));
}

/// Hold a Looper pad, pick another layer or open a Play page, let go: the sound ends, the pad
/// goes dark and the overdub records the release.
#[test]
fn a_finger_up_taken_elsewhere_lets_the_looper_pad_up() {
    let tile = platform_core::grid_index(2, 3);
    for play_page in [false, true] {
        let mut runner = hold_looper(4);
        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        let on = words(&press, false);
        assert_eq!(on.len(), 1, "play page {play_page}: {on:?}");
        if play_page {
            let row = (0..GRID_HEIGHT)
                .find(|row| play_page_at(PlayBank::Technical, *row).is_some())
                .unwrap();
            fn_grid_tap(&mut runner, GRID_WIDTH - 1, row);
            assert_ne!(runner.active_play_mode, ActivePlayMode::None);
        } else {
            fn_grid_tap(&mut runner, 0, display_layer_index_from_y(1));
            assert_eq!(runner.active_layer_index, 1);
        }
        pulse_step(&mut runner);

        let release = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 3 }),
        );

        assert_eq!(
            words(&release, false),
            [on[0].replace('+', "-")],
            "play page {play_page}"
        );
        let engine = &runner.layers[0].engine;
        assert!(
            !engine.model().unwrap().tiles[tile],
            "play page {play_page}"
        );
        assert_eq!(
            engine.serialized_state().unwrap()["steps"][1],
            json!([{ "tile": tile, "kind": "release" }]),
            "play page {play_page}"
        );
    }
}
