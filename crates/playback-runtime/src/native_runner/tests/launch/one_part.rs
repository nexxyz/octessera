//! A layer with one part, as it does not scan: every action is for the whole layer, and nothing waits or
//! stays paused that no tile shows, also as parts come and go. Under a scan line every behavior has two.

use super::*;

fn scan_mode(runner: &mut NativeRunner, layer: usize, mode: &str) {
    runner.catch_up_menu();
    set_menu_enum(runner, &format!("layers.{layer}.link.scanMode"), mode);
}

/// L2 plays Keys under a scan line.
fn scanned_keys() -> NativeRunner {
    let mut runner = playing();
    runner.select_layer_behavior(WORLD, "keys").unwrap();
    scan_mode(&mut runner, WORLD, "scanning");
    runner
}

fn both(runner: &NativeRunner, layer: usize) -> [bool; 2] {
    LayerClock::ALL.map(|clock| part_paused(runner, layer, clock))
}

/// Whether a tile of the page, or a rate, shows that something waits on `layer`.
fn shows_waiting(runner: &NativeRunner, layer: usize) -> bool {
    LaunchAction::ALL
        .iter()
        .any(|action| runner.launch_applies(*action, layer) && runner.launch_waits(*action, layer))
}

#[test]
fn each_pause_tile_takes_back_the_other_ones_pause() {
    for (first, second) in [(PauseBehavior, PauseLayer), (PauseLayer, PauseBehavior)] {
        let mut runner = playing();
        tap_and_land(&mut runner, first, WORLD);
        assert_eq!(both(&runner, WORLD), [true; 2], "{first:?}");
        assert_eq!(toast(&runner), "L2 paused");
        tap_and_land(&mut runner, second, WORLD);
        assert_eq!(both(&runner, WORLD), [false; 2], "{second:?}");
    }
}

#[test]
fn a_press_on_either_tile_takes_the_other_ones_press_back() {
    let mut runner = playing();
    run_to(&mut runner, 10);
    for action in [RestartLayer, RestartBehavior] {
        tap(&mut runner, action, WORLD);
        assert!(runner.launch_waits(RestartLayer, WORLD));
        assert!(runner.launch_waits(RestartBehavior, WORLD));
        let other = if action == RestartLayer {
            RestartBehavior
        } else {
            RestartLayer
        };
        tap(&mut runner, other, WORLD);
        assert_eq!(toast(&runner), "L2 canceled");
        assert_eq!(runner.play_live.waiting_presses, NOTHING);
    }
}

/// A rate or a Scan Dir takes the place of a waiting press for the layer whole, so taking it back
/// leaves nothing.
#[test]
fn a_setting_takes_the_place_of_the_whole_press() {
    let mut runner = playing();
    run_to(&mut runner, 10);
    for _ in 0..2 {
        tap(&mut runner, RestartLayer, WORLD);
        tap_rate(&mut runner, 6, WORLD, false);
        tap_rate(&mut runner, 6, WORLD, false);
        assert_eq!(runner.play_live.waiting_presses, NOTHING);
    }
}

/// A scan switched on later stays paused with its layer, its tile shows it, and one press lets both go.
#[test]
fn a_scan_switched_on_is_paused_as_its_layer_is() {
    for presses in [
        vec![PauseBehavior],
        vec![PauseLayer],
        vec![PauseLayer, PauseBehavior],
    ] {
        let mut runner = playing();
        for action in &presses {
            tap_and_land(&mut runner, *action, WORLD);
        }
        scan_mode(&mut runner, WORLD, "scanning");
        scan_every_lit_step(&mut runner.layers[WORLD].link);
        runner.refresh_all_layer_links();
        let is_paused = presses.len() == 1;
        assert_eq!(runner.launch_pauses(PauseScan, WORLD, false), is_paused);
        let now = runner.transport.current_ppqn_pulse;
        let heard = run_to(&mut runner, now + 200);
        assert_eq!(notes_of(&heard, WORLD).is_empty(), is_paused, "{presses:?}");
    }
}

/// A part that goes takes its pause with it: the layer is paused if the part left is.
#[test]
fn the_part_left_says_whether_the_layer_is_paused() {
    for (action, is_paused) in [(PauseBehavior, true), (PauseScan, false)] {
        let mut runner = playing();
        tap_and_land(&mut runner, action, SCAN);
        scan_mode(&mut runner, SCAN, "none");
        assert_eq!(both(&runner, SCAN), [is_paused; 2], "{action:?}");
        scan_mode(&mut runner, SCAN, "scanning");
        assert_eq!(both(&runner, SCAN), [is_paused; 2], "{action:?}");
    }
}

/// A press for the layer whose parts come at different steps still comes whole once its scan is off.
#[test]
fn a_press_for_the_layer_outlasts_its_scan() {
    let mut runner = playing();
    runner.layers[SCAN].link.scan_unit = "1/2".into();
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    set_launch_at(&mut runner, Step);
    run_to(&mut runner, 5);
    tap(&mut runner, PauseLayer, SCAN);
    scan_mode(&mut runner, SCAN, "none");
    run_to(&mut runner, 48);
    assert!(paused(&runner, SCAN));
    assert_eq!(runner.play_live.waiting_presses, NOTHING);
}

/// Whatever waits when another behavior is picked, a tile shows it or it is gone.
#[test]
fn a_behavior_pick_leaves_nothing_waiting_unseen() {
    for to in ["keys", "none", "euclid"] {
        for action in LaunchAction::ALL {
            let mut runner = playing();
            run_to(&mut runner, 10);
            tap(&mut runner, action, SCAN);
            runner.select_layer_behavior(SCAN, to).unwrap();
            let shows = shows_waiting(&runner, SCAN);
            assert_eq!(runner.change_is_queued(), shows, "{to} {action:?}");
        }
    }
}

/// The toast names the layer, also when the press acts at once, as while stopped.
#[test]
fn a_pause_at_once_says_that_the_layer_is_paused() {
    let mut runner = band();
    for action in [PauseLayer, PauseBehavior] {
        tap(&mut runner, action, WORLD);
        assert_eq!(toast(&runner), "L2 paused");
        tap(&mut runner, action, WORLD);
        assert_eq!(toast(&runner), "L2 playing");
    }
}

#[test]
fn a_rate_that_waits_on_keys_outlasts_a_scan_edit() {
    let mut runner = playing();
    runner.select_layer_behavior(WORLD, "keys").unwrap();
    run_to(&mut runner, 5);
    runner.handle_play_rate_press(6, WORLD);
    scan_mode(&mut runner, WORLD, "scanning");
    internal_pulses(&mut runner, 96);
    assert_eq!(runner.layer_step_rate_pulses(WORLD), 24);
}

/// Restart strikes the note that sounds again.
#[test]
fn a_restart_of_keys_ends_the_note_that_sounds() {
    let mut runner = scanned_keys();
    runner.select_active_layer(WORLD).unwrap();
    runner.active_play_mode = ActivePlayMode::None;
    set_launch_at(&mut runner, Beat);
    for x in [0, 3] {
        device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": 2 }));
    }
    run_to(&mut runner, 40);
    tap(&mut runner, RestartLayer, WORLD);
    run_to(&mut runner, 47);
    assert_eq!(notes_of(&internal_pulses(&mut runner, 1), WORLD).len(), 1);
}

/// Nothing the player does to the scan line reaches the behavior: its tiles and its count stay those of a
/// twin whose line was left alone, with presses going on.
#[test]
fn no_behavior_notices_what_its_scan_line_does() {
    for (behavior, config) in [
        ("keys", json!({ "quantize": "step" })),
        ("keys", json!({ "quantize": "immediate" })),
        ("looper", json!({ "mode": "overdub" })),
        ("sequencer", json!({})),
        ("life", json!({})),
    ] {
        for edit in [
            None,
            Some(("scanUnit", "1/2")),
            Some(("scanAxis", "rows")),
            Some(("scanDirection", "reverse")),
            Some(("scanMode", "none")),
        ] {
            let world = |acts: bool| {
                let mut runner = playing();
                runner.select_layer_behavior(WORLD, behavior).unwrap();
                runner.layers[WORLD].behavior_config = config.clone();
                runner.restart_layer(WORLD).unwrap();
                scan_mode(&mut runner, WORLD, "scanning");
                set_launch_at(&mut runner, Step);
                // Out of time with the song, so a sync that reached the behavior would move it.
                internal_pulses(&mut runner, 5);
                runner.start_clock_over(WORLD, LayerClock::Behavior);
                let mut seen = Vec::new();
                for round in 0..6 {
                    match edit.filter(|_| acts && round == 2) {
                        Some((key, value)) => {
                            runner.catch_up_menu();
                            set_menu_enum(
                                &mut runner,
                                &format!("layers.{WORLD}.link.{key}"),
                                value,
                            );
                        }
                        None if acts && edit.is_none() => {
                            let action = [PauseScan, RestartScan, SyncScan][round % 3];
                            runner.press_launch(action, WORLD, false).unwrap();
                        }
                        None => {}
                    }
                    runner.select_active_layer(WORLD).unwrap();
                    runner.active_play_mode = ActivePlayMode::None;
                    for kind in ["grid_press", "grid_release"] {
                        device_input(&mut runner, json!({ "type": kind, "x": round, "y": 2 }));
                        for _ in 0..17 {
                            internal_pulses(&mut runner, 1);
                            let ticks = runner.transport.layer_clocks[WORLD]
                                .count(LayerClock::Behavior)
                                .ticks;
                            seen.push((ticks, runner.layers[WORLD].engine.model().tiles));
                        }
                    }
                }
                assert!(seen.iter().any(|(_, tiles)| tiles.contains(&true)));
                seen
            };
            assert!(world(true) == world(false), "{behavior} {config} {edit:?}");
        }
    }
}

/// A new Step Rate waits beside a pause of the line, and both come.
#[test]
fn a_step_rate_waits_beside_a_pause_of_the_scan() {
    let mut runner = playing();
    run_to(&mut runner, 10);
    tap(&mut runner, PauseScan, SCAN);
    tap_rate(&mut runner, 6, SCAN, false);
    run_to(&mut runner, 96);
    assert_eq!(runner.layer_step_rate_pulses(SCAN), 24);
    assert_eq!(both(&runner, SCAN), [false, true]);
}

/// A key held on Keys stays lit while the behavior is paused or starts over, so the scan line plays it
/// on; let go while paused, it goes dark at once.
#[test]
fn a_held_key_stays_lit_for_the_scan_line() {
    for action in [PauseBehavior, RestartBehavior, RestartLayer] {
        let mut runner = scanned_keys();
        runner.layers[WORLD].behavior_config = json!({ "quantize": "step" });
        runner.restart_layer(WORLD).unwrap();
        runner.select_active_layer(WORLD).unwrap();
        runner.active_play_mode = ActivePlayMode::None;
        set_launch_at(&mut runner, Beat);
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
        run_to(&mut runner, 30);
        let lit = |runner: &NativeRunner| runner.layers[WORLD].engine.model().tiles.contains(&true);
        assert!(lit(&runner));
        runner.press_launch(action, WORLD, false).unwrap();
        for _ in 0..200 {
            internal_pulses(&mut runner, 1);
            assert!(lit(&runner), "{action:?}");
        }
        device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 2 }),
        );
        if action != PauseBehavior {
            internal_pulses(&mut runner, 48);
        }
        assert!(!lit(&runner), "{action:?} let go");
    }
}

/// A single step on a layer that does not scan moves its behavior alone: the line a scan switched on
/// later has is where the song puts it.
#[test]
fn a_single_step_moves_no_line_of_a_layer_that_does_not_scan() {
    let mut runner = playing();
    run_to(&mut runner, 40);
    play_key(&mut runner);
    runner.select_active_layer(WORLD).unwrap();
    held(&mut runner, "button_fn", |runner| {
        turn_main(runner, 1);
    });
    scan_mode(&mut runner, WORLD, "scanning");
    assert!(!runner.launch_is_out_of_time(SyncScan, WORLD));
}
