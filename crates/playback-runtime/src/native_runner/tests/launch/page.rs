//! What the Launch page shows: its colors, the blink of what waits, dark layers, Scan Dir, the
//! Fn layer column and the pickers' names.

use super::*;
use platform_core::palette::{BEHAVIOR_PRIMARY_RED as RED, BLACK, BLUE, GREEN, WHITE, YELLOW};

fn page_tiles(runner: &mut NativeRunner, layer: usize) -> Vec<Value> {
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    let leds = led_tiles(&runner.snapshot().unwrap());
    runner.active_play_mode = ActivePlayMode::None;
    (0..GRID_WIDTH)
        .map(|x| leds[display_index(x, layer)].clone())
        .collect()
}

fn colors(rgbs: [[u8; 3]; GRID_WIDTH]) -> Vec<Value> {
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

#[test]
fn each_grid_row_shows_its_layers_state() {
    let mut runner = playing();
    run_to(&mut runner, 10);
    let actions = [
        GREEN,
        dim_rgb(WHITE, 3),
        dim_rgb(BLUE, 4),
        dim_rgb(WHITE, 3),
        dim_rgb(YELLOW, 4),
    ];
    let dark = dim_rgb(WHITE, 5);
    let [pause, launch, freeze, restart, sync] = actions;
    assert_eq!(
        page_tiles(&mut runner, SCAN),
        colors([pause, launch, freeze, restart, sync, WHITE, dark, dark])
    );
    assert_eq!(
        page_tiles(&mut runner, WORLD),
        colors([pause, launch, freeze, BLACK, sync, BLACK, BLACK, BLACK])
    );
    assert_eq!(page_tiles(&mut runner, EMPTY), colors([BLACK; GRID_WIDTH]));

    put_off_time(&mut runner, LOOPER);
    let state = &mut runner.play_live.launch[LOOPER];
    (state.paused, state.frozen) = (true, true);
    assert_eq!(
        page_tiles(&mut runner, LOOPER),
        colors([RED, launch, BLUE, BLACK, YELLOW, BLACK, BLACK, BLACK])
    );
}

#[test]
fn a_waiting_tile_blinks_in_the_color_it_goes_to() {
    let mut runner = playing();
    run_to(&mut runner, 10);
    assert!(!runner.shows_blinking_tile());
    for action in [Pause, Launch, Freeze, RestartScan] {
        tap(&mut runner, action, SCAN);
    }
    tap_column(&mut runner, 6, SCAN);
    let sync = dim_rgb(YELLOW, 4);
    let off = dim_rgb(WHITE, 5);
    blink(&mut runner, true);
    assert_eq!(
        page_tiles(&mut runner, SCAN),
        colors([RED, WHITE, BLUE, WHITE, sync, WHITE, WHITE, off])
    );
    blink(&mut runner, false);
    assert_eq!(
        page_tiles(&mut runner, SCAN),
        colors([BLACK, BLACK, BLACK, BLACK, sync, WHITE, BLACK, off])
    );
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

#[test]
fn an_empty_layer_and_a_layer_that_does_not_scan_ignore_their_dark_tiles() {
    let mut runner = playing();
    for column in 0..GRID_WIDTH {
        tap_column(&mut runner, column, EMPTY);
    }
    assert_eq!(runner.play_live.launch, NOTHING);
    for column in [3, 5, 6, 7] {
        tap_column(&mut runner, column, WORLD);
        assert_eq!(toast(&runner), "L2 not scanning");
    }
    assert_eq!(runner.play_live.launch, NOTHING);
}

/// Scan Dir is Link's own setting: shown and saved at once, heard at Launch At; at `step` the line
/// turns where it is, else it runs the new way from the layer's own beat or bar, in time.
#[test]
fn scan_dir_edits_link_and_lands_at_launch_at() {
    let key = "layers.0.link.scanDirection";
    for (at, due) in [(Step, 0), (Beat, 72), (Bar, 96)] {
        let mut runner = playing();
        set_launch_at(&mut runner, at);
        run_to(&mut runner, 50);
        let column = |runner: &NativeRunner| place(runner, SCAN).1[0] % GRID_WIDTH;
        assert_eq!(column(&runner), 4);
        tap_column(&mut runner, 6, SCAN);
        assert_eq!(runner.menu.value_for_key(key).as_deref(), Some("reverse"));
        let saved = runner.config_payload();
        let link = &saved["runtimeConfig"]["layers"][0]["link"];
        assert_eq!(link["scanDirection"], "reverse");
        if at == Step {
            assert_eq!(toast(&runner), "L1 dir reverse");
            run_to(&mut runner, 60);
            assert_eq!(column(&runner), 3, "turned on the spot");
            assert_eq!(runner.transport.layer_origins[SCAN], 0);
            continue;
        }
        assert_eq!(toast(&runner), format!("L1 waits for {}", at.wire_name()));
        run_to(&mut runner, due - 1);
        assert_eq!(
            runner.layers[SCAN].link.scan_direction,
            ScanDirection::Forward
        );
        run_to(&mut runner, due);
        assert_eq!(
            runner.layers[SCAN].link.scan_direction,
            ScanDirection::Reverse
        );
        assert_eq!(column(&runner), 7 - due as usize / 12 % GRID_WIDTH);
        assert_eq!(runner.transport.layer_origins[SCAN], 0);
    }
}

#[test]
fn a_waiting_scan_dir_is_taken_back_and_shift_sets_every_scan() {
    let key = "layers.0.link.scanDirection";
    for back in [5, 6] {
        let mut runner = playing();
        run_to(&mut runner, 50);
        tap_column(&mut runner, 6, SCAN);
        tap_column(&mut runner, back, SCAN);
        assert_eq!(toast(&runner), "L1 canceled");
        assert!(runner.layers[SCAN].waiting_scan.is_none());
        assert_eq!(runner.menu.value_for_key(key).as_deref(), Some("forward"));
        run_to(&mut runner, 100);
        assert_eq!(
            runner.layers[SCAN].link.scan_direction,
            ScanDirection::Forward
        );
    }
    let mut runner = band();
    runner.layers[PAGES].link.scan_mode = ScanMode::Scanning;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    held(&mut runner, "button_shift", |runner| {
        tap_column(runner, 7, SCAN);
    });
    assert_eq!(toast(&runner), "All dir ping-pong");
    for layer in LAYERS {
        let turned = runner.layers[layer].link.scan_direction == ScanDirection::PingPong;
        assert_eq!(turned, [SCAN, PAGES].contains(&layer), "L{}", layer + 1);
    }
}

/// A Launch At wait of Scan Dir stays through another Link edit of the layer, at Change At `step`
/// too, and follows Launch At when that changes.
#[test]
fn a_waiting_scan_dir_stays_through_other_link_edits() {
    let mut runner = playing();
    set_menu_enum(&mut runner, "layers.0.link.changeAt", "step");
    run_to(&mut runner, 50);
    tap_column(&mut runner, 6, SCAN);
    set_menu_enum(&mut runner, "layers.0.link.scanLanes", "mono");
    assert!(runner.layers[SCAN].waiting_scan.is_some());
    set_launch_at(&mut runner, Step);
    run_to(&mut runner, 60);
    assert!(runner.layers[SCAN].waiting_scan.is_none());
    assert_eq!(place(&runner, SCAN).1[0] % GRID_WIDTH, 3, "turned there");
}

#[test]
fn a_paused_layer_is_red_in_the_layer_column() {
    let mut runner = band();
    runner.play_live.launch[SCAN].paused = true;
    runner.play_live.launch[WORLD].paused = true;
    runner.handle_trigger_gate_grid_press(0, WORLD);
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    for (play_page, world) in [(false, dim_rgb(RED, 4)), (true, RED)] {
        if play_page {
            runner.active_play_mode = ActivePlayMode::Page(PlayMode::Mix);
        }
        let leds = led_tiles(&runner.snapshot().unwrap());
        assert_eq!(leds[display_index(0, SCAN)], led_rgb(RED));
        assert_eq!(leds[display_index(0, WORLD)], led_rgb(world));
    }
}

#[test]
fn a_bound_action_that_does_nothing_on_its_layer_says_so() {
    let mut runner = playing();
    for (key, says) in [
        ("restartScan.1", "L2 Restart Scan not active"),
        ("pause.5", "L6 Pause Layer not active"),
    ] {
        press_key(&mut runner, &format!("aux1.click.launch.{key}"));
        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "aux1" }),
        );
        assert_eq!(toast(&runner), says);
    }
    assert_eq!(runner.play_live.launch, NOTHING);
}

#[test]
fn every_toast_of_the_page_fits_the_screen() {
    let mut runner = playing();
    let mut said = Vec::new();
    for at in ChangeAt::ALL {
        set_launch_at(&mut runner, at);
        for action in LaunchAction::ALL {
            for shift in [false, true] {
                for _ in 0..2 {
                    if shift {
                        shift_tap(&mut runner, action, SCAN);
                    } else {
                        tap(&mut runner, action, SCAN);
                    }
                    said.push(toast(&runner));
                    internal_pulses(&mut runner, 96);
                    said.push(toast(&runner));
                }
            }
        }
    }
    for text in said {
        assert!(text.chars().count() <= 17, "{text}");
    }
}

/// A Scan Dir tile takes a waiting Scan Unit along to Launch At; taken back, the unit gets its own
/// bar again.
#[test]
fn a_scan_dir_taken_back_gives_a_waiting_scan_unit_its_moment_again() {
    for (taken_back, due) in [(false, 72), (true, 96)] {
        let mut runner = playing();
        set_launch_at(&mut runner, Beat);
        run_to(&mut runner, 50);
        runner.catch_up_menu();
        set_menu_enum(&mut runner, "layers.0.link.scanUnit", "1/16");
        runner.catch_up_menu();
        tap_column(&mut runner, 6, SCAN);
        assert_eq!(toast(&runner), "L1 waits for beat");
        if taken_back {
            runner.catch_up_menu();
            tap_column(&mut runner, 6, SCAN);
            assert_eq!(toast(&runner), "L1 canceled");
        }
        run_to(&mut runner, due - 1);
        assert_eq!(runner.layers[SCAN].link.scan_unit, "1/8");
        run_to(&mut runner, due);
        assert_eq!(runner.layers[SCAN].link.scan_unit, "1/16");
        let direction = runner.layers[SCAN].link.scan_direction;
        assert_eq!(direction == ScanDirection::Forward, taken_back);
        assert_eq!(runner.play_live.launch[SCAN], LayerLaunch::default());
    }
}

/// A behavior pick takes a Scan Dir that waited with it, so what is set after it lands as ever.
#[test]
fn a_pick_over_a_waiting_scan_dir_leaves_nothing_behind() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    tap_column(&mut runner, 6, SCAN);
    runner.catch_up_menu();
    runner.select_layer_behavior(SCAN, "life").unwrap();
    set_launch_at(&mut runner, Step);
    runner.catch_up_menu();
    set_menu_enum(&mut runner, "algorithmStep", "1/16");
    run_to(&mut runner, 95);
    assert_ne!(runner.step_pulses_for_layer(SCAN), 6);
    run_to(&mut runner, 96);
    assert_eq!(runner.step_pulses_for_layer(SCAN), 6);
    assert!(runner.layers[SCAN].waiting_step_rate.is_none());
}

/// A shorter Scan Unit that lands with a Scan Dir at `step` goes on in time, one step a pulse.
#[test]
fn a_scan_unit_that_lands_with_a_scan_dir_at_step_strikes_no_step_twice() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    runner.catch_up_menu();
    set_menu_enum(&mut runner, "layers.0.link.scanUnit", "1/16");
    runner.catch_up_menu();
    tap_column(&mut runner, 6, SCAN);
    set_launch_at(&mut runner, Step);
    let ticks = |runner: &NativeRunner| runner.layers[SCAN].engine.interpretation_tick();
    let mut stepped = Vec::new();
    for pulse in 51..=78 {
        let before = ticks(&runner);
        run_to(&mut runner, pulse);
        match ticks(&runner) - before {
            0 => {}
            1 => stepped.push(pulse),
            more => panic!("{more} steps at {pulse}"),
        }
    }
    // At 60 the line turns one step back and plays one, so its count stands.
    assert_eq!(stepped, [66, 72, 78]);
    assert_eq!(runner.layers[SCAN].link.scan_unit, "1/16");
}

/// Another scan edit leaves a waiting Scan Dir its Launch At, whatever Change At says.
#[test]
fn another_scan_edit_leaves_a_waiting_scan_dir_its_moment() {
    let mut runner = playing();
    set_menu_enum(&mut runner, "layers.0.link.changeAt", "step");
    run_to(&mut runner, 50);
    tap_column(&mut runner, 6, SCAN);
    runner.catch_up_menu();
    set_menu_enum(&mut runner, "layers.0.link.scanAxis", "rows");
    run_to(&mut runner, 95);
    let direction = |runner: &NativeRunner| runner.layers[SCAN].link.scan_direction;
    assert_eq!(direction(&runner), ScanDirection::Forward);
    run_to(&mut runner, 96);
    assert_eq!(direction(&runner), ScanDirection::Reverse);
    assert_eq!(runner.layers[SCAN].link.scan_axis, ScanAxis::Rows);
}

/// A bound action that does nothing on its layer says so, as on the page.
#[test]
fn a_bound_action_that_does_nothing_says_so() {
    let mut runner = playing();
    runner.press_launch(RestartScan, WORLD, false).unwrap();
    assert_eq!(toast(&runner), "L2 Restart Scan not active");
    assert_eq!(runner.play_live.launch, NOTHING);
}

/// A Restart Scan that waits comes to nothing on a layer that no longer scans.
#[test]
fn a_waiting_restart_scan_drops_when_the_layer_stops_scanning() {
    let mut runner = playing();
    set_menu_enum(&mut runner, "layers.0.link.changeAt", "step");
    run_to(&mut runner, 50);
    tap(&mut runner, RestartScan, SCAN);
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    assert!(runner.shows_blinking_tile());
    set_menu_enum(&mut runner, "layers.0.link.scanMode", "none");
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    assert!(!runner.shows_blinking_tile());
    runner.display.toast = None;
    run_to(&mut runner, 120);
    assert_eq!(runner.transport.layer_origins[SCAN], 0);
    assert_eq!(toast(&runner), "");
    assert_eq!(runner.play_live.launch[SCAN], LayerLaunch::default());

    tap(&mut runner, Launch, SCAN);
    runner.select_layer_behavior(SCAN, "none").unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
    assert!(!runner.shows_blinking_tile());
}
