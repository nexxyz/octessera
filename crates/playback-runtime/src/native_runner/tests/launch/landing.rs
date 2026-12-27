//! When an action comes: at the layer's next step, or the song's next beat or bar, whichever
//! control pressed it.

use super::*;

type Route = fn(&mut NativeRunner, LaunchAction, usize);

fn aux(runner: &mut NativeRunner, action: LaunchAction, layer: usize) {
    press_key(
        runner,
        &format!("aux1.click.launch.{}.{layer}", action.wire_name()),
    );
    device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
}

fn fader(runner: &mut NativeRunner, action: LaunchAction, layer: usize) {
    set_menu_number(runner, "play.faders.actionCols", 1);
    set_menu_enum(runner, "play.faders.tile.type", "action");
    let key = format!(
        "play.faders.tile.action.launch.{}.{layer}",
        action.wire_name()
    );
    press_key(runner, &key);
    press_key(runner, "play.faders.tile.map");
    grid_tap(runner, 7, 7);
    back(runner);
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    grid_tap(runner, 7, 7);
    runner.active_play_mode = ActivePlayMode::None;
}

/// Whether `action` has come on `layer` at the pulse just played.
fn has_landed(runner: &NativeRunner, action: LaunchAction, layer: usize) -> bool {
    let state = runner.play_live.launch[layer];
    let pulse = runner.transport.swung_ppqn_pulse;
    match action {
        Pause => state.paused,
        Freeze => state.frozen,
        Launch | RestartScan => {
            runner.transport.layer_origins[layer] == pulse
                && runner.transport.layer_ticks[layer] == 1
        }
        Sync => runner.transport.layer_origins[layer] == 0 && runner.layer_is_in_time(layer),
    }
}

#[test]
fn every_action_comes_at_launch_at_from_every_control() {
    let routes: [(&str, Route); 3] = [("page", tap), ("Aux", aux), ("Faders", fader)];
    for (route, press) in routes {
        for at in ChangeAt::ALL {
            for action in LaunchAction::ALL {
                for layer in LAYERS {
                    let mut runner = playing();
                    if !runner.launch_applies(action, layer) {
                        assert_eq!((action, layer == SCAN), (RestartScan, false));
                        continue;
                    }
                    set_launch_at(&mut runner, at);
                    let step = u64::from(STEPS[layer]);
                    let (mut origin, mut next) = (0, 101_u64.next_multiple_of(step));
                    if action == Sync {
                        run_to(&mut runner, 100);
                        put_off_time(&mut runner, layer);
                        origin = 100;
                        // The song's grid, not the layer's own.
                        next = 102_u64.next_multiple_of(step);
                    }
                    run_to(&mut runner, 101);
                    let due = match at {
                        Step => next,
                        Beat => 120,
                        Bar => 192,
                    };
                    press(&mut runner, action, layer);
                    let case = format!("{route}, {action:?} on L{} at {at:?}", layer + 1);
                    let waits = format!("L{} waits for {}", layer + 1, at.wire_name());
                    assert_eq!(toast(&runner), waits, "{case}");
                    assert!(
                        runner.play_live.launch[layer].waiting.holds(action),
                        "{case}"
                    );
                    run_to(&mut runner, due - 1);
                    assert!(!has_landed(&runner, action, layer), "{case}: early");
                    assert_eq!(runner.transport.layer_origins[layer], origin, "{case}");
                    run_to(&mut runner, due);
                    assert!(has_landed(&runner, action, layer), "{case}: late");
                    let said = match action {
                        Pause => "paused",
                        Launch => "launched",
                        Freeze => "frozen",
                        RestartScan => "scan restart",
                        Sync => "in time",
                    };
                    assert_eq!(toast(&runner), format!("L{} {said}", layer + 1), "{case}");
                    assert_eq!(runner.play_live.launch[layer].waiting, Default::default());
                    for other in LAYERS.into_iter().filter(|other| *other != layer) {
                        assert_eq!(runner.transport.layer_origins[other], 0, "{case}");
                        assert_eq!(runner.play_live.launch[other], LayerLaunch::default());
                    }
                }
            }
        }
    }
}

/// A launched layer plays from its launch what it plays from Play.
#[test]
fn a_launched_layer_starts_like_play_wherever_it_starts() {
    for layer in LAYERS {
        for (at, pulse) in [(Step, 101), (Beat, 97), (Bar, 100)] {
            let mut runner = playing();
            set_launch_at(&mut runner, at);
            run_to(&mut runner, pulse);
            tap(&mut runner, Launch, layer);
            let mut downbeat = Vec::new();
            while runner.play_live.launch[layer].waiting.launch {
                downbeat = internal_pulses(&mut runner, 1);
            }
            let mut fresh = band();
            let play = press_play(&mut fresh);
            let case = format!("L{} at {at:?}", layer + 1);
            assert_eq!(notes_of(&downbeat, layer), notes_of(&play, layer), "{case}");
            assert_eq!(place(&runner, layer), place(&fresh, layer), "{case}");
            assert_same_from_here(&mut runner, &mut fresh, layer, &case);
        }
    }
}

/// Restart Scan starts the line over and leaves the world's tiles.
#[test]
fn restart_scan_starts_only_the_line_over() {
    let mut runner = playing();
    runner.layers[WORLD].link.scan_mode = ScanMode::Scanning;
    runner.refresh_all_layer_links();
    set_launch_at(&mut runner, Step);
    run_to(&mut runner, 41);
    let twin_tiles = {
        let mut twin = playing();
        twin.layers[WORLD].link.scan_mode = ScanMode::Scanning;
        twin.refresh_all_layer_links();
        run_to(&mut twin, 48);
        place(&twin, WORLD).0
    };
    tap(&mut runner, RestartScan, WORLD);
    run_to(&mut runner, 48);
    let (tiles, line, _) = place(&runner, WORLD);
    assert_eq!(tiles, twin_tiles, "the world took its step");
    assert_eq!(line[0] % GRID_WIDTH, 0);
}

/// Sync Layer brings each layer to where one that never left is.
#[test]
fn a_synced_layer_goes_on_like_one_that_never_left() {
    for layer in LAYERS.into_iter().filter(|layer| *layer != WORLD) {
        for at in ChangeAt::ALL {
            let mut runner = playing();
            let mut twin = playing();
            set_launch_at(&mut runner, at);
            run_to(&mut runner, 125);
            run_to(&mut twin, 125);
            put_off_time(&mut runner, layer);
            run_to(&mut runner, 130);
            tap(&mut runner, Sync, layer);
            while runner.play_live.launch[layer].waiting.sync {
                internal_pulses(&mut runner, 1);
            }
            let now = runner.transport.current_ppqn_pulse;
            run_to(&mut twin, now);
            let case = format!("L{} at {at:?}", layer + 1);
            assert!(runner.layer_is_in_time(layer), "{case}");
            if layer == PAGES {
                // The page in view stays, so only where it turns is the same.
                for _ in 0..200 {
                    let turns = [&mut runner, &mut twin].map(|one| {
                        let page =
                            |one: &NativeRunner| one.layers[PAGES].engine.state().page_in_view();
                        let before = page(one);
                        internal_pulses(one, 1);
                        page(one) != before
                    });
                    assert_eq!(turns[0], turns[1], "{case}");
                }
            } else {
                if layer == LOOPER {
                    // A press the loop was put past comes with its next pass.
                    run_to(&mut runner, now + 30);
                    run_to(&mut twin, now + 30);
                }
                assert_same_from_here(&mut runner, &mut twin, layer, &case);
            }
        }
    }
}

/// A launch offset stays through a Link change, which waits for the layer's own bar, and one Sync
/// ends where a layer that never left is.
#[test]
fn a_launch_offset_stays_through_a_scan_change_until_a_sync() {
    let mut runner = playing();
    let mut twin = playing();
    set_launch_at(&mut runner, Beat);
    run_to(&mut runner, 20);
    tap(&mut runner, Launch, SCAN);
    run_to(&mut runner, 130);
    assert_eq!(runner.transport.layer_origins[SCAN], 24);
    set_menu_enum(&mut runner, "layers.0.link.scanDirection", "reverse");
    run_to(&mut runner, 24 + 192 - 1);
    assert_eq!(
        runner.layers[SCAN].link.scan_direction,
        ScanDirection::Forward
    );
    run_to(&mut runner, 24 + 192);
    assert_eq!(
        runner.layers[SCAN].link.scan_direction,
        ScanDirection::Reverse
    );
    assert_eq!(runner.transport.layer_origins[SCAN], 24 + 192);
    assert!(!runner.layer_is_in_time(SCAN));
    tap(&mut runner, Sync, SCAN);
    run_to(&mut runner, 240);

    run_to(&mut twin, 130);
    set_menu_enum(&mut twin, "layers.0.link.scanDirection", "reverse");
    run_to(&mut twin, 240);
    assert!(runner.layer_is_in_time(SCAN));
    assert_same_from_here(&mut runner, &mut twin, SCAN, "synced");
}

/// Launch At counts the song's beats and bars, wherever the layer's own are.
#[test]
fn a_launched_layer_still_answers_on_the_songs_bar() {
    let mut runner = playing();
    set_launch_at(&mut runner, Beat);
    run_to(&mut runner, 20);
    tap(&mut runner, Launch, SCAN);
    run_to(&mut runner, 30);
    set_launch_at(&mut runner, Bar);
    tap(&mut runner, Launch, SCAN);
    tap(&mut runner, Pause, SCAN);
    run_to(&mut runner, 96);
    assert_eq!(runner.transport.layer_origins[SCAN], 96);
    assert!(runner.play_live.launch[SCAN].paused);
}

/// Swing and pulses read many at once change neither when an action comes nor what plays.
#[test]
fn swung_and_coarse_pulses_land_every_action_the_same() {
    for swing in [(1, 1), (7, 1), (2, 1)] {
        for at in ChangeAt::ALL {
            for action in LaunchAction::ALL {
                let run = |batch: u32| {
                    let mut runner = band();
                    (runner.transport.swing_a, runner.transport.swing_b) = swing;
                    set_launch_at(&mut runner, at);
                    press_play(&mut runner);
                    run_to(&mut runner, 48);
                    if action == Sync {
                        put_off_time(&mut runner, SCAN);
                    }
                    shift_tap(&mut runner, action, SCAN);
                    let mut heard = Vec::new();
                    for _ in 0..240 / batch {
                        heard.extend(musical_note_ons(&internal_pulses(&mut runner, batch)));
                    }
                    let origins = runner.transport.layer_origins;
                    let places = LAYERS.map(|layer| place(&runner, layer));
                    (heard, origins, places)
                };
                let fine = run(1);
                // Shift paused every layer, and at `step` right away.
                assert_eq!(fine.0.is_empty(), (action, at) == (Pause, Step));
                for batch in [5, 24] {
                    assert_eq!(
                        run(batch),
                        fine,
                        "{action:?} at {at:?}, {swing:?} by {batch}"
                    );
                }
            }
        }
    }
}
