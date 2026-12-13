use super::*;

#[test]
pub(crate) fn fn_left_column_selects_layers_while_in_play_overlay_and_exits_overlay() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Fx);
    runner.display.ui.fn_held = true;

    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 1 }));

    assert_eq!(runner.active_layer_index, 1);
    assert_eq!(runner.active_play_mode, ActivePlayMode::None);
}

fn tap(runner: &mut NativeRunner, x: usize, y: usize) {
    for kind in ["grid_press", "grid_release"] {
        let _ = device_input(runner, json!({ "type": kind, "x": x, "y": y }));
    }
}

fn toast(runner: &NativeRunner) -> Option<&str> {
    runner
        .display
        .toast
        .as_ref()
        .map(|toast| toast.message.as_str())
}

/// Every tile of the Transpose page through device input sets the interval the Play page spec
/// gives it: columns 1..7 a three-octave piano, white keys C D E F G A B on rows 1, 3 and 5 an
/// octave apart, center C at x=1, y=3 no transpose, and the five black keys C# D# F# G# A# in
/// piano order on rows 2, 4 and 6; rows 0 and 7 hold no keys. Shift + the left column turns
/// transpose off for every eligible layer, and on again.
#[test]
pub(crate) fn transpose_page_tiles_set_the_spec_intervals() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for button in ["button_shift", "button_fn"] {
        let _ = device_input(&mut runner, json!({ "type": button, "pressed": true }));
    }
    tap(&mut runner, GRID_WIDTH - 1, 2);
    for button in ["button_fn", "button_shift"] {
        let _ = device_input(&mut runner, json!({ "type": button, "pressed": false }));
    }
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Transpose)
    );
    let white = [0, 2, 4, 5, 7, 9, 11];
    let black = [1, 3, 6, 8, 10];
    for y in 0..GRID_HEIGHT {
        let mut keys = Vec::new();
        for x in 1..GRID_WIDTH {
            // From an offset no key sets, so each key shows its own interval.
            runner.transpose.offsets[0] = 99;
            tap(&mut runner, x, y);
            let offset = runner.play_transpose_offset_for_layer(0);
            if offset != 99 {
                keys.push(offset);
                let expected = format!("Transpose {offset:+}");
                assert_eq!(toast(&runner), Some(expected.as_str()));
            }
        }
        let expected = match y {
            1 | 3 | 5 => white
                .map(|semitone| semitone + 12 * (y as i8 - 3) / 2)
                .to_vec(),
            2 | 4 | 6 => black
                .map(|semitone| semitone + 12 * (y as i8 - 4) / 2)
                .to_vec(),
            _ => Vec::new(),
        };
        assert_eq!(keys, expected, "row {y}");
    }
    tap(&mut runner, 1, 3);
    assert_eq!(runner.play_transpose_offset_for_layer(0), 0, "center C");
    tap(&mut runner, 5, 3);
    for (enabled, expected) in [(false, "Transpose all off"), (true, "Transpose all on")] {
        let _ = device_input(
            &mut runner,
            json!({ "type": "button_shift", "pressed": true }),
        );
        tap(&mut runner, 0, 6);
        let _ = device_input(
            &mut runner,
            json!({ "type": "button_shift", "pressed": false }),
        );
        assert_eq!(toast(&runner), Some(expected));
        assert_eq!(runner.transpose.enabled[0], enabled);
        let offset = if enabled { 7 } else { 0 };
        assert_eq!(runner.play_transpose_offset_for_layer(0), offset);
    }
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": true }),
    );
    tap(&mut runner, 0, 6);
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": false }),
    );
    assert_eq!(runner.play_transpose_offset_for_layer(0), 0, "all off");
    tap(&mut runner, 0, 0);
    assert_eq!(
        runner.play_transpose_offset_for_layer(0),
        7,
        "a layer's own tile turns it back on after Transpose all off"
    );
}
