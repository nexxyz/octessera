use super::midi_note_in::press_play;
use super::*;
use crate::native_runner::launch::{LaunchAction, PartAction};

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
    set_menu(&mut runner, "layers.2.link.scanUnit", "1/16");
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
    assert!(!runner.change_is_queued());
    let layers = runner.config_payload()["runtimeConfig"]["layers"].clone();
    assert_eq!(layers[2]["link"]["scanUnit"], "1/4T");
}

#[test]
fn shift_press_on_a_layer_that_is_not_scanning_changes_nothing() {
    let mut runner = rate_runner();
    let step_rate = runner.transport.layer_algorithm_step_pulses[2];
    let scan_unit = runner.layers[2].link.scan_unit.clone();

    shift_press(&mut runner, 5, 2);
    assert_eq!(toast(&runner), "L3 not scanning");
    assert_eq!(runner.layers[2].link.scan_mode, ScanMode::None);
    assert_eq!(runner.layers[2].link.scan_unit, scan_unit);
    assert_eq!(runner.transport.layer_algorithm_step_pulses[2], step_rate);
    assert!(!runner.change_is_queued());
}

#[test]
fn shift_press_on_another_tile_syncs_nothing() {
    let mut runner = rate_runner();
    let _ = press(&mut runner, 6, 1);
    shift_press(&mut runner, 2, 1);
    assert!(!runner.change_is_queued());
    assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 24);
}

fn waits(runner: &NativeRunner, action: PartAction, clock: LayerClock) -> bool {
    runner.waiting_action(1, clock) == Some(action)
}

/// The lit tile is Sync Behavior, and in the Shift view Sync Scan: a part that started over off the
/// beat waits blinking for Launch At and lands in time with the song; the other one stays off.
#[test]
fn pressing_the_lit_tile_syncs_the_part_whose_rate_it_shows() {
    let views = [
        (press_tile as Tap, LayerClock::Behavior, "behavior"),
        (shift_press, LayerClock::Line, "scan"),
    ];
    for (tap, clock, part) in views {
        for (launch_at, at) in [
            (LaunchAt::Step, 108),
            (LaunchAt::Beat, 120),
            (LaunchAt::Bar, 192),
        ] {
            let mut runner = rate_runner();
            set_menu(&mut runner, "layers.1.link.scanMode", "scanning");
            set_menu(&mut runner, "layers.1.link.scanUnit", "1/8");
            runner.launch_at = launch_at;
            press_play(&mut runner);
            let _ = internal_pulses(&mut runner, 90);
            for clock in LayerClock::ALL {
                runner.start_clock_over(1, clock);
            }
            let _ = internal_pulses(&mut runner, 10);

            tap(&mut runner, 4, 1);
            let word = launch_at.wire_name();
            assert_eq!(toast(&runner), format!("L2 waits for {word}"));
            assert!(runner.shows_blinking_tile());
            let _ = internal_pulses(&mut runner, at - 101);
            assert!(waits(&runner, PartAction::Sync, clock), "{word}");
            let _ = internal_pulses(&mut runner, 1);
            assert_eq!(runner.transport.current_ppqn_pulse, u64::from(at));
            assert!(!runner.change_is_queued(), "{word}");
            assert_eq!(toast(&runner), format!("L2 {part} in time"));
            for one in LayerClock::ALL {
                assert_eq!(runner.clock_stands_in_time(1, one), one == clock, "{word}");
            }
            assert!(!runner.shows_blinking_tile());
            assert_eq!(runner.step_pulses(1, clock), 12);
        }
    }
}

#[test]
fn a_second_press_of_the_lit_tile_takes_the_first_back() {
    let mut runner = rate_runner();
    press_play(&mut runner);
    let _ = internal_pulses(&mut runner, 90);
    let _ = press(&mut runner, 4, 1);
    assert!(waits(&runner, PartAction::Sync, LayerClock::Behavior));
    let _ = press(&mut runner, 4, 1);
    assert_eq!(toast(&runner), "L2 canceled");
    assert!(!runner.change_is_queued());
}

/// A new rate waits for Launch At with the old one lit, on both views. Its tile takes it back, and a
/// Sync on the lit one takes its place.
#[test]
fn a_waiting_rate_blinks_and_either_tile_ends_the_wait() {
    for scan_view in [false, true] {
        for back in [2, 6] {
            let mut runner = rate_runner();
            if scan_view {
                set_menu(&mut runner, "layers.1.link.scanMode", "scanning");
            }
            let tap = if scan_view { shift_press } else { press_tile };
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
            let says = if back == 2 {
                "canceled"
            } else {
                "waits for bar"
            };
            assert_eq!(toast(&runner), format!("L2 {says}"));
            assert_eq!(runner.shows_blinking_tile(), back != 2);
            let _ = internal_pulses(&mut runner, 200);
            assert_eq!(runner.step_pulses_for_layer(1), 24, "back at {back}");
        }
    }
}

type Tap = fn(&mut NativeRunner, usize, usize);

fn press_tile(runner: &mut NativeRunner, x: usize, y: usize) {
    let _ = press(runner, x, y);
}

#[test]
fn a_slower_rate_lands_its_next_step_on_the_beat() {
    let mut runner = rate_runner();
    runner.launch_at = LaunchAt::Step;
    let _ = press(&mut runner, 2, 1);
    assert_eq!(runner.transport.layer_algorithm_step_pulses[1], 6);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.stand_on(9);

    let _ = press(&mut runner, 6, 1);
    assert_eq!(toast(&runner), "L2 waits for step");
    let mut steps_at = Vec::new();
    for _ in 0..40 {
        let _ = internal_pulses(&mut runner, 1);
        let pulse = runner.transport.current_ppqn_pulse;
        if runner
            .note_step_pulses(1)
            .is_some_and(|(last, _)| last == pulse)
        {
            steps_at.push(pulse);
        }
    }
    assert_eq!(steps_at, [24, 48]);
}

mod resync;
