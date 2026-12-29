//! What the Launch page shows: its colors, the blink of what waits, dark layers, Scan Dir, its last
//! column, the Fn layer column and the pickers' names.

use super::*;
use platform_core::palette::{
    BEHAVIOR_PRIMARY_RED as RED, BLACK, BLUE, GREEN, MAGENTA, WHITE, YELLOW,
};

fn page_tiles(runner: &mut NativeRunner, layer: usize) -> Vec<Value> {
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    let leds = led_tiles(&runner.snapshot().unwrap());
    runner.active_play_mode = ActivePlayMode::None;
    (0..GRID_WIDTH - 1)
        .map(|x| leds[display_index(x, layer)].clone())
        .collect()
}

fn colors(rgbs: [[u8; 3]; GRID_WIDTH - 1]) -> Vec<Value> {
    rgbs.into_iter().map(led_rgb).collect()
}

/// Puts the blink in its lit half, or its dark one.
fn blink(runner: &mut NativeRunner, lit: bool) {
    let transients = &mut runner.display.transients;
    let mut now = transients.now();
    while transients.blink_is_lit(now) != lit {
        now = transients.next_blink_after(now);
    }
    transients.set_test_now(now);
}

fn dir(runner: &NativeRunner, layer: usize) -> ScanDirection {
    runner.layers[layer].link.scan_direction
}

#[test]
fn each_grid_row_shows_its_layers_state() {
    let mut runner = playing();
    run_to(&mut runner, 10);
    let dim = dim_rgb(WHITE, 3);
    assert_eq!(
        page_tiles(&mut runner, SCAN),
        colors([GREEN, GREEN, GREEN, dim, dim, dim, BLUE])
    );
    assert_eq!(
        page_tiles(&mut runner, WORLD),
        colors([GREEN, GREEN, BLACK, dim, dim, BLACK, BLACK])
    );
    assert_eq!(
        page_tiles(&mut runner, EMPTY),
        colors([BLACK; GRID_WIDTH - 1])
    );

    runner.start_clock_over(SCAN, LayerClock::Line);
    assert_eq!(
        page_tiles(&mut runner, SCAN),
        colors([GREEN, GREEN, GREEN, YELLOW, dim, YELLOW, BLUE]),
        "its scan is out of time"
    );
    runner.set_clock_paused(SCAN, LayerClock::Line, true);
    runner.layers[SCAN].link.scan_direction = ScanDirection::Reverse;
    assert_eq!(
        page_tiles(&mut runner, SCAN),
        colors([GREEN, GREEN, RED, dim, dim, dim, MAGENTA]),
        "what is paused is not out of time"
    );
    runner.set_clock_paused(SCAN, LayerClock::Behavior, true);
    runner.layers[SCAN].link.scan_direction = ScanDirection::PingPong;
    assert_eq!(
        page_tiles(&mut runner, SCAN),
        colors([RED, RED, RED, dim, dim, dim, WHITE])
    );
}

/// The Keys behavior has nothing that moves by itself: its layer shows only the layer's own tiles.
#[test]
fn a_layer_played_by_hand_has_no_behavior_tiles() {
    let mut runner = playing();
    runner.select_layer_behavior(WORLD, "keys").unwrap();
    let dim = dim_rgb(WHITE, 3);
    assert_eq!(
        page_tiles(&mut runner, WORLD),
        colors([GREEN, BLACK, BLACK, dim, BLACK, BLACK, BLACK])
    );
}

#[test]
fn a_waiting_tile_blinks_in_the_color_of_what_it_waits_with() {
    let dim = dim_rgb(WHITE, 3);
    for (action, lit, dark) in [
        (
            PauseLayer,
            [RED, RED, RED, dim, dim, dim, BLUE],
            [BLACK, BLACK, BLACK, dim, dim, dim, BLUE],
        ),
        (
            RestartLayer,
            [GREEN, GREEN, GREEN, WHITE, WHITE, WHITE, BLUE],
            [GREEN, GREEN, GREEN, BLACK, BLACK, BLACK, BLUE],
        ),
        (
            SyncScan,
            [GREEN, GREEN, GREEN, dim, dim, YELLOW, BLUE],
            [GREEN, GREEN, GREEN, dim, dim, BLACK, BLUE],
        ),
    ] {
        let mut runner = playing();
        run_to(&mut runner, 10);
        assert!(!runner.shows_blinking_tile());
        tap(&mut runner, action, SCAN);
        blink(&mut runner, true);
        assert_eq!(page_tiles(&mut runner, SCAN), colors(lit), "{action:?}");
        blink(&mut runner, false);
        assert_eq!(page_tiles(&mut runner, SCAN), colors(dark), "{action:?}");
        assert!(!runner.shows_blinking_tile(), "on no page");
        runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
        let now = runner.display.transients.now();
        let turn = runner.display.transients.next_blink_after(now);
        assert_eq!(
            runner.next_display_state_deadline_after(Some(now)),
            Some(turn),
            "the next frame is due at the blink"
        );
    }
}

#[test]
fn dark_tiles_and_shift_with_pause_do_nothing() {
    let mut runner = playing();
    for column in 0..GRID_WIDTH - 1 {
        tap_column(&mut runner, column, EMPTY);
    }
    assert_eq!(runner.play_live.waiting_presses, NOTHING);
    for column in [2, 5, 6] {
        tap_column(&mut runner, column, WORLD);
        assert_eq!(toast(&runner), "L2 not scanning");
    }
    held(&mut runner, "button_shift", |runner| {
        for column in 0..3 {
            tap_column(runner, column, SCAN);
        }
    });
    for row in 3..7 {
        tap_column(&mut runner, 7, row);
    }
    assert_eq!(runner.play_live.waiting_presses, NOTHING);
}

#[test]
fn the_last_column_holds_all_and_launch_at() {
    let mut runner = playing();
    let column = |runner: &mut NativeRunner| {
        runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
        let leds = led_tiles(&runner.snapshot().unwrap());
        let tiles = (0..GRID_HEIGHT).rev();
        tiles
            .map(|y| leds[display_index(7, y)].clone())
            .collect::<Vec<_>>()
    };
    let dim = dim_rgb(GREEN, 5);
    let expected = |all: [u8; 3], bar: [u8; 3], beat: [u8; 3], step: [u8; 3]| {
        [all, BLACK, BLACK, BLACK, BLACK, bar, beat, step].map(led_rgb)
    };
    assert_eq!(column(&mut runner), expected(dim, GREEN, dim, dim));
    for (row, at) in [(1, Beat), (0, Step), (2, Bar)] {
        tap_column(&mut runner, 7, row);
        assert_eq!(runner.launch_at, at);
        assert_eq!(toast(&runner), format!("Launch at {}", at.wire_name()));
        runner.catch_up_menu();
        let row = runner.menu.value_for_key("play.launch.launchAt");
        assert_eq!(row.as_deref(), Some(at.wire_name()));
        let saved = runner.config_payload();
        assert_eq!(saved["runtimeConfig"]["launchAt"], at.wire_name());
    }
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    assert_eq!(column(&mut runner), expected(GREEN, GREEN, dim, dim));
}

/// Scan Dir turns the line round where it is, at `step`, beat and bar alike, and reads the column it is
/// on again. The setting changes with it, in the menu and in a save.
#[test]
fn scan_dir_turns_the_line_where_it_is_at_launch_at() {
    let key = "layers.0.link.scanDirection";
    for (at, due, reads) in [(Step, 60, 4), (Beat, 72, 5), (Bar, 96, 7)] {
        let mut runner = playing();
        set_launch_at(&mut runner, at);
        run_to(&mut runner, 50);
        let column = |runner: &NativeRunner| place(runner, SCAN).1[0] % GRID_WIDTH;
        assert_eq!(column(&runner), 4);
        tap_column(&mut runner, 6, SCAN);
        assert_eq!(toast(&runner), format!("L1 waits for {}", at.wire_name()));
        run_to(&mut runner, due - 1);
        assert_eq!(dir(&runner, SCAN), ScanDirection::Forward);
        assert_eq!(column(&runner), reads);
        run_to(&mut runner, due);
        assert_eq!(dir(&runner, SCAN), ScanDirection::Reverse);
        assert_eq!(toast(&runner), "L1 scan reverse");
        for back in 0..=reads {
            assert_eq!(column(&runner), reads - back, "{at:?}");
            internal_pulses(&mut runner, 12);
        }
        runner.catch_up_menu();
        assert_eq!(runner.menu.value_for_key(key).as_deref(), Some("reverse"));
        let saved = runner.config_payload();
        let link = &saved["runtimeConfig"]["layers"][0]["link"];
        assert_eq!(link["scanDirection"], "reverse");
        let turned_on_the_bar = at == Bar;
        assert_eq!(in_time(&runner, SCAN), turned_on_the_bar, "{at:?}");
    }
}

/// A bar forward, a bar in reverse and so on, turned from the page on each bar, plays what a ping-pong
/// plays.
#[test]
fn turned_on_every_bar_the_line_plays_a_ping_pong() {
    let mut runner = playing();
    let mut twin = band();
    twin.layers[SCAN].link.scan_direction = ScanDirection::PingPong;
    twin.refresh_all_layer_links();
    press_play(&mut twin);
    for pulse in 1..=6 * 96 {
        if pulse % 96 == 40 {
            // Reverse is one on from Forward, and Forward one back from it.
            if pulse / 96 % 2 == 0 {
                tap_column(&mut runner, 6, SCAN);
            } else {
                held(&mut runner, "button_shift", |runner| {
                    tap_column(runner, 6, SCAN);
                });
            }
        }
        let [ours, theirs] = [&mut runner, &mut twin].map(|one| {
            let heard = internal_pulses(one, 1);
            (notes_of(&heard, SCAN), place(one, SCAN))
        });
        assert_eq!(ours, theirs, "{pulse}");
    }
}

/// Each press goes one Scan Dir on from the one that waits, with Shift one back, and back at the one
/// that plays nothing waits.
#[test]
fn scan_dir_presses_go_round_and_with_all_every_scan_goes_along() {
    use ScanDirection::{PingPong, Reverse};
    let mut runner = playing();
    run_to(&mut runner, 50);
    let waiting = |runner: &NativeRunner| match runner.waiting_action(SCAN, LayerClock::Line) {
        Some(PartAction::Turn(direction)) => Some(direction),
        _ => None,
    };
    for expected in [Some(Reverse), Some(PingPong), None, Some(Reverse)] {
        tap_column(&mut runner, 6, SCAN);
        assert_eq!(waiting(&runner), expected);
    }
    for expected in [None, Some(PingPong), Some(Reverse), None] {
        held(&mut runner, "button_shift", |runner| {
            tap_column(runner, 6, SCAN);
        });
        assert_eq!(waiting(&runner), expected);
        assert_eq!(toast(&runner) == "L1 canceled", expected.is_none());
    }

    let mut runner = band();
    runner.layers[PAGES].link.scan_mode = ScanMode::Scanning;
    runner.layers[PAGES].link.scan_direction = Reverse;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    held(&mut runner, "button_shift", |runner| {
        grid_tap(runner, 6, SCAN);
    });
    assert_eq!(toast(&runner), "2 layers scan ping-pong");
    for layer in LAYERS {
        let turned = dir(&runner, layer) == PingPong;
        assert_eq!(turned, [SCAN, PAGES].contains(&layer), "L{}", layer + 1);
    }
}

/// Where the pressed tile's press takes its Scan Dir back, no other layer turns.
#[test]
fn canceling_a_scan_dir_with_all_cancels_it_on_every_layer() {
    let mut runner = band();
    runner.layers[PAGES].link.scan_mode = ScanMode::Scanning;
    runner.layers[PAGES].link.scan_direction = ScanDirection::Reverse;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    press_play(&mut runner);
    run_to(&mut runner, 10);
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    for _ in 0..3 {
        grid_tap(&mut runner, 6, SCAN);
    }
    assert_eq!(toast(&runner), "All canceled");
    assert_eq!(runner.play_live.waiting_presses, NOTHING);
}

#[test]
fn a_waiting_scan_dir_stays_through_a_link_edit() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    tap_column(&mut runner, 6, SCAN);
    runner.catch_up_menu();
    set_menu_enum(&mut runner, "layers.0.link.scanAxis", "rows");
    run_to(&mut runner, 95);
    assert_eq!(dir(&runner, SCAN), ScanDirection::Forward);
    assert_eq!(runner.layers[SCAN].link.scan_axis, ScanAxis::Rows);
    run_to(&mut runner, 96);
    assert_eq!(dir(&runner, SCAN), ScanDirection::Reverse);
}

/// What waits for a scan comes to nothing on a layer that no longer scans, and all of it on one that
/// is empty.
#[test]
fn a_press_for_a_part_that_went_comes_to_nothing() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    tap(&mut runner, RestartScan, SCAN);
    runner.catch_up_menu();
    set_menu_enum(&mut runner, "layers.0.link.scanMode", "none");
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    assert!(!runner.shows_blinking_tile());
    assert!(!runner.change_is_queued());
    runner.display.toast = None;
    run_to(&mut runner, 120);
    assert_eq!(toast(&runner), "");

    tap(&mut runner, RestartLayer, SCAN);
    runner.select_layer_behavior(SCAN, "none").unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    assert!(!runner.shows_blinking_tile());
    assert!(!runner.change_is_queued());
}

/// A layer with one part is red with that part paused, one with two only with both.
#[test]
fn a_paused_layer_is_red_in_the_layer_column() {
    let mut runner = band();
    runner.layers[PAGES].link.scan_mode = ScanMode::Scanning;
    runner.refresh_all_layer_links();
    tap(&mut runner, PauseBehavior, PAGES);
    tap(&mut runner, PauseLayer, SCAN);
    tap(&mut runner, PauseLayer, WORLD);
    tap(&mut runner, PauseBehavior, PATTERN);
    runner.handle_trigger_gate_grid_press(0, WORLD);
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    for (play_page, world) in [(false, dim_rgb(RED, 4)), (true, RED)] {
        if play_page {
            runner.active_play_mode = ActivePlayMode::Page(PlayMode::Mix);
        }
        let leds = led_tiles(&runner.snapshot().unwrap());
        assert_eq!(leds[display_index(0, SCAN)], led_rgb(RED));
        assert_eq!(leds[display_index(0, WORLD)], led_rgb(world));
        let pattern = if play_page { RED } else { dim_rgb(RED, 4) };
        assert_eq!(leds[display_index(0, PATTERN)], led_rgb(pattern));
        let pages = &leds[display_index(0, PAGES)];
        assert!(*pages != led_rgb(RED) && *pages != led_rgb(dim_rgb(RED, 4)));
    }
}

#[test]
fn a_bound_action_that_does_nothing_on_its_layer_says_so() {
    let mut runner = playing();
    for (key, says) in [
        ("restartScan.1", "L2 Restart Scan not active"),
        ("pauseLayer.5", "L6 Pause Layer not active"),
    ] {
        press_key(&mut runner, &format!("aux1.click.launch.{key}"));
        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "aux1" }),
        );
        assert_eq!(toast(&runner), says);
    }
    assert_eq!(runner.play_live.waiting_presses, NOTHING);
}

/// What a press answers stands still on the screen; a landing on one part may scroll.
#[test]
fn the_answer_to_a_press_fits_the_screen() {
    let mut runner = playing();
    for at in LaunchAt::ALL {
        set_launch_at(&mut runner, at);
        for action in LaunchAction::ALL {
            for all in [false, true] {
                for _ in 0..2 {
                    match all {
                        true => tap_with_all(&mut runner, action, SCAN),
                        false => tap(&mut runner, action, SCAN),
                    }
                    let text = toast(&runner);
                    assert!(text.chars().count() <= 17, "{text}");
                }
            }
        }
    }
}
