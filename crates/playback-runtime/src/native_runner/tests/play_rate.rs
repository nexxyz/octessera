use super::midi_note_in::press_play;
use super::*;

fn press(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    let mut messages = device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    messages.extend(device_input(
        runner,
        json!({ "type": "grid_release", "x": x, "y": y }),
    ));
    messages
}

fn shift(runner: &mut NativeRunner, pressed: bool) {
    let _ = device_input(
        runner,
        json!({ "type": "button_shift", "pressed": pressed }),
    );
}

fn shift_press(runner: &mut NativeRunner, x: usize, y: usize) {
    shift(runner, true);
    let _ = press(runner, x, y);
    shift(runner, false);
}

fn set_menu(runner: &mut NativeRunner, key: &str, value: &str) {
    runner.menu.set_enum_value_for_key(key, value);
    runner.apply_or_schedule_menu_key(key).unwrap();
}

fn rate_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[5].behavior_id = "none".into();
    for button in ["button_shift", "button_fn"] {
        let _ = device_input(&mut runner, json!({ "type": button, "pressed": true }));
    }
    let opened = press(&mut runner, GRID_WIDTH - 1, 3);
    for button in ["button_fn", "button_shift"] {
        let _ = device_input(&mut runner, json!({ "type": button, "pressed": false }));
    }
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Rate)
    );
    assert_eq!(snapshot_from(&opened)["display"]["toast"], "Rate");
    runner
}

fn toast(runner: &NativeRunner) -> String {
    runner
        .display
        .toast
        .as_ref()
        .map(|toast| toast.message.clone())
        .unwrap_or_default()
}

fn tile(runner: &NativeRunner, x: usize, y: usize) -> Value {
    led_tiles(&runner.snapshot().unwrap())[display_index(x, y)].clone()
}

#[test]
fn rate_tiles_set_each_layers_saved_step_rate() {
    let mut runner = rate_runner();

    let _ = press(&mut runner, 6, 0);
    assert_eq!(toast(&runner), "L1 rate 1/4");
    assert_eq!(runner.layer_step_rate_pulses(runner.active_layer_index), 24);
    assert_eq!(
        runner.menu.value_for_key("algorithmStep").as_deref(),
        Some("1/4")
    );

    let _ = press(&mut runner, 1, 2);
    assert_eq!(toast(&runner), "L3 rate 1/16T");
    assert_eq!(runner.transport.layer_algorithm_step_pulses[2], 4);
    assert_eq!(runner.layer_step_rate_pulses(runner.active_layer_index), 24);

    let layers = runner.config_payload()["runtimeConfig"]["layers"].clone();
    assert_eq!(layers[0]["build"]["stepRate"], "1/4");
    assert_eq!(layers[2]["build"]["stepRate"], "1/16T");
}

#[test]
fn rate_leds_light_the_current_rate_and_skip_empty_layers() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 1, 2);

    assert_eq!(tile(&runner, 1, 2), led_rgb(platform_core::palette::BLUE));
    assert_eq!(
        tile(&runner, 2, 2),
        led_rgb(dim_rgb(platform_core::palette::GREEN, 5))
    );
    assert_eq!(
        tile(&runner, 3, 2),
        led_rgb(dim_rgb(platform_core::palette::BLUE, 5))
    );
    for x in 0..GRID_WIDTH {
        assert_eq!(tile(&runner, x, 5), led_rgb(platform_core::palette::BLACK));
    }

    runner.transport.layer_algorithm_step_pulses[3] = 96;
    for x in 0..GRID_WIDTH {
        assert_ne!(tile(&runner, x, 3), led_rgb(platform_core::palette::GREEN));
        assert_ne!(tile(&runner, x, 3), led_rgb(platform_core::palette::BLUE));
    }

    let before = runner.transport.layer_algorithm_step_pulses[5];
    let _ = press(&mut runner, 0, 5);
    assert_eq!(runner.transport.layer_algorithm_step_pulses[5], before);
}

#[test]
fn shift_view_shows_scan_units_and_dims_layers_that_are_not_scanning() {
    let mut runner = rate_runner();
    set_menu(&mut runner, "layers.2.link.scanMode", "scanning");
    let _ = press(&mut runner, 4, 2);

    shift(&mut runner, true);
    assert_eq!(tile(&runner, 2, 2), led_rgb(platform_core::palette::WHITE));
    assert_eq!(
        tile(&runner, 4, 2),
        led_rgb(dim_rgb(platform_core::palette::WHITE, 5))
    );
    assert_eq!(
        tile(&runner, 3, 2),
        led_rgb(dim_rgb(platform_core::palette::BLUE, 5))
    );
    for x in 0..GRID_WIDTH {
        assert_ne!(tile(&runner, x, 1), led_rgb(platform_core::palette::WHITE));
        assert_ne!(tile(&runner, x, 1), led_rgb(platform_core::palette::GREEN));
        assert_eq!(tile(&runner, x, 5), led_rgb(platform_core::palette::BLACK));
    }

    shift(&mut runner, false);
    assert_eq!(tile(&runner, 4, 2), led_rgb(platform_core::palette::GREEN));
    assert_eq!(
        tile(&runner, 2, 2),
        led_rgb(dim_rgb(platform_core::palette::GREEN, 5))
    );
}

#[test]
fn shift_press_sets_the_saved_scan_unit_and_leaves_step_rate() {
    let mut runner = rate_runner();
    set_menu(&mut runner, "layers.2.link.scanMode", "scanning");
    let step_rate = runner.transport.layer_algorithm_step_pulses[2];
    let marks = runner.fast_autosave_marks;

    shift_press(&mut runner, 5, 2);
    assert_eq!(toast(&runner), "L3 scan 1/4T");
    assert_eq!(runner.layers[2].link.scan_unit, "1/4T");
    assert_eq!(runner.step_pulses_for_layer(2), 16);
    assert_eq!(
        runner
            .menu
            .value_for_key("layers.2.link.scanUnit")
            .as_deref(),
        Some("1/4T")
    );
    assert_eq!(runner.transport.layer_algorithm_step_pulses[2], step_rate);
    assert!(runner.fast_autosave_marks > marks);
    assert!(!runner.play_live.launch[2].waiting.rate_sync);
    let layers = runner.config_payload()["runtimeConfig"]["layers"].clone();
    assert_eq!(layers[2]["link"]["scanUnit"], "1/4T");
}

#[test]
fn shift_press_on_a_layer_that_is_not_scanning_changes_nothing() {
    let mut runner = rate_runner();
    let step_rate = runner.transport.layer_algorithm_step_pulses[2];

    shift_press(&mut runner, 5, 2);
    assert_eq!(toast(&runner), "L3 not scanning");
    assert_eq!(runner.layers[2].link.scan_mode, ScanMode::None);
    assert_eq!(runner.layers[2].link.scan_unit, "1/16");
    assert_eq!(runner.transport.layer_algorithm_step_pulses[2], step_rate);
    assert!(!runner.play_live.launch[2].waiting.rate_sync);
}

#[test]
fn shift_press_on_another_tile_no_longer_resyncs() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 6, 1);
    shift_press(&mut runner, 2, 1);
    assert!(!runner.play_live.launch[1].waiting.rate_sync);
    assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 24);
}

/// The lit tile is a Sync Layer at the layer's Change At, not at Launch At: a layer launched off
/// the beat waits blinking for the song's next step, beat or bar, and lands on the song's grid.
#[test]
fn pressing_the_lit_step_rate_tile_syncs_the_layer_at_its_change_at() {
    for (change_at, at) in [
        (ChangeAt::Step, 114),
        (ChangeAt::Beat, 120),
        (ChangeAt::Bar, 192),
    ] {
        let mut runner = rate_runner();
        runner.launch_at = ChangeAt::Step;
        let _ = press(&mut runner, 6, 1);
        runner.layers[1].link.change_at = change_at;
        press_play(&mut runner);
        let _ = internal_pulses(&mut runner, 90);
        for clock in LayerClock::ALL {
            runner.start_steps(1, clock, 90, 90);
        }
        let _ = internal_pulses(&mut runner, 10);
        assert!(!runner.layer_is_in_time(1));

        let _ = press(&mut runner, 6, 1);
        let word = change_at.wire_name();
        assert_eq!(toast(&runner), format!("L2 waits for {word}"));
        assert!(runner.shows_blinking_tile());
        let _ = internal_pulses(&mut runner, at - 101);
        assert!(runner.play_live.launch[1].waiting.rate_sync, "{word}");
        let _ = internal_pulses(&mut runner, 1);
        assert_eq!(runner.transport.current_ppqn_pulse, u64::from(at));
        assert!(!runner.play_live.launch[1].waiting.rate_sync, "{word}");
        assert_eq!(toast(&runner), "L2 in time");
        assert_eq!(runner.transport.layer_origins[1], 0);
        assert!(runner.layer_is_in_time(1), "{word}");
        assert!(!runner.shows_blinking_tile());
        assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 24);
    }
}

#[test]
fn a_second_press_of_the_lit_tile_or_a_layer_in_time_leaves_nothing_waiting() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 6, 1);
    press_play(&mut runner);
    let _ = internal_pulses(&mut runner, 90);
    let _ = press(&mut runner, 6, 1);
    assert_eq!(toast(&runner), "L2 in time");
    assert!(!runner.play_live.launch[1].waiting.rate_sync);

    for clock in LayerClock::ALL {
        runner.start_steps(1, clock, 90, 90);
    }
    let _ = press(&mut runner, 6, 1);
    assert!(runner.play_live.launch[1].waiting.rate_sync);
    let _ = press(&mut runner, 6, 1);
    assert_eq!(toast(&runner), "L2 canceled");
    assert!(!runner.play_live.launch[1].waiting.rate_sync);
}

/// A new rate waits for the layer's Change At with the old one lit; its tile or the lit one takes
/// it back, on both views.
#[test]
fn a_waiting_rate_blinks_and_either_tile_takes_it_back() {
    for scan_view in [false, true] {
        for back in [2, 6] {
            let mut runner = rate_runner();
            if scan_view {
                set_menu(&mut runner, "layers.1.link.scanMode", "scanning");
            }
            let tap = if scan_view { shift_press } else { tap_tile };
            tap(&mut runner, 6, 1);
            press_play(&mut runner);
            let _ = internal_pulses(&mut runner, 30);
            assert!(!runner.shows_blinking_tile());

            tap(&mut runner, 2, 1);
            assert_eq!(toast(&runner), "L2 waits for bar");
            assert_eq!(runner.step_pulses_for_layer(1), 24, "the old rate plays on");
            assert!(runner.shows_blinking_tile());
            shift(&mut runner, scan_view);
            let color = if scan_view {
                platform_core::palette::WHITE
            } else {
                platform_core::palette::GREEN
            };
            assert_eq!(
                tile(&runner, 6, 1),
                led_rgb(color),
                "the playing one stays lit"
            );
            let now = runner.display.transients.now();
            let turn = runner.display.transients.next_blink_after(now);
            let mut shown = Vec::new();
            for blink in 0..2 {
                runner
                    .display
                    .transients
                    .set_test_now(turn + std::time::Duration::from_millis(250 * blink));
                shown.push(tile(&runner, 2, 1));
            }
            assert!(shown.contains(&led_rgb(color)), "{shown:?}");
            assert!(shown.contains(&led_rgb(platform_core::palette::BLACK)));
            shift(&mut runner, false);

            tap(&mut runner, back, 1);
            assert_eq!(toast(&runner), "L2 canceled");
            assert!(!runner.shows_blinking_tile());
            let _ = internal_pulses(&mut runner, 200);
            assert_eq!(runner.step_pulses_for_layer(1), 24, "back at {back}");
        }
    }
}

fn tap_tile(runner: &mut NativeRunner, x: usize, y: usize) {
    let _ = press(runner, x, y);
}

#[test]
fn a_slower_rate_lands_its_next_step_on_the_beat() {
    let mut runner = rate_runner();
    runner.layers[1].link.change_at = ChangeAt::Step;
    let _ = press(&mut runner, 2, 1);
    assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 6);
    runner.transport.transport = RuntimeTransportState::Playing;
    for _ in 0..9 {
        let _ = internal_pulses(&mut runner, 1);
    }
    let engine_steps = |runner: &NativeRunner| runner.layers[1].engine.interpretation_tick();
    let before = engine_steps(&runner);

    let _ = press(&mut runner, 6, 1);
    assert_eq!(toast(&runner), "L2 rate 1/4");
    let mut steps_at = Vec::new();
    for _ in 0..40 {
        let _ = internal_pulses(&mut runner, 1);
        if engine_steps(&runner) != before + steps_at.len() {
            steps_at.push(runner.transport.current_ppqn_pulse);
        }
    }
    assert_eq!(steps_at, [24, 48]);
}

mod resync;
