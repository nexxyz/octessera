use super::*;
use crate::oled_frame::{
    clip_log, presentation_input_from_snapshot, render_oled_frame, OledPresentationMetrics,
    TOAST_RECT,
};

const WARNING: &str = "May flicker/hang";

fn runner_with_grid_bright(board: bool, value: u8) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: board,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.skip_startup_splash();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["gridBrightness"] = json!(value);
    runner.apply_config_payload(payload).unwrap();
    assert_eq!(runner.display.ui.grid_brightness, value);
    assert_ne!(toast(&runner), Some(WARNING), "a load never warns");
    runner.display.toast = None;
    assert!(runner.menu.focus_item_key("gridBrightness"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    runner
}

fn toast(runner: &NativeRunner) -> Option<&str> {
    runner.display.toast.as_ref().map(|toast| &*toast.message)
}

fn turn(runner: &mut NativeRunner, delta: i8) -> Vec<RunnerMessage> {
    device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": delta, "id": "main" }),
    )
}

#[test]
fn a_board_warns_once_each_time_grid_bright_goes_above_20() {
    let mut runner = runner_with_grid_bright(true, 15);
    for (delta, value, warns) in [
        (1, 20, false),
        (1, 25, true),
        (1, 30, false),
        (-1, 25, false),
        (-1, 20, false),
        (1, 25, true),
    ] {
        runner.display.toast = None;
        turn(&mut runner, delta);
        assert_eq!(runner.display.ui.grid_brightness, value);
        assert_eq!(toast(&runner), warns.then_some(WARNING), "at {value}");
    }
}

#[test]
fn a_board_loaded_above_20_and_the_simulator_get_no_warning() {
    for (board, value) in [(true, 25), (false, 20)] {
        let mut runner = runner_with_grid_bright(board, value);
        turn(&mut runner, 1);
        assert_eq!(runner.display.ui.grid_brightness, value + 5);
        assert_eq!(toast(&runner), None, "board {board}");
    }
}

#[test]
fn the_grid_bright_warning_shows_whole_on_the_oled() {
    assert!(WARNING.chars().count() <= TOAST_RECT.columns());
    for font in ["octessera", "original"] {
        let mut runner = runner_with_grid_bright(true, 20);
        runner.display.ui.main_font = font.into();
        let snapshot = snapshot_from(&turn(&mut runner, 1));
        assert_eq!(snapshot["display"]["toast"], WARNING);
        let mut input =
            presentation_input_from_snapshot(&snapshot, OledPresentationMetrics::default())
                .unwrap()
                .unwrap();
        input.animation = Default::default();
        clip_log::start();
        let shown = render_oled_frame(&input);
        assert_eq!(clip_log::take(), Vec::<String>::new());
        input.display.toast = String::new();
        let bare = render_oled_frame(&input);
        assert!(shown != bare, "the toast is drawn");
    }
}
