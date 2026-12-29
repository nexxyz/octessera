//! When a press comes: at the part's next step in the song, or the next beat or bar, whichever control
//! pressed it.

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

/// Whether `action` has come on `layer`, whose parts were put off time before a Sync.
fn has_landed(runner: &NativeRunner, action: LaunchAction, layer: usize) -> bool {
    let mut parts = action.parts().iter();
    parts.all(|clock| {
        let count = runner.transport.layer_clocks[layer].count(*clock);
        match action {
            PauseLayer | PauseBehavior | PauseScan => count.paused,
            // A line that is not there starts over with its behavior, and counts no step.
            RestartLayer | RestartBehavior | RestartScan => {
                count.ticks <= u64::from(runner.layer_has_part(layer, *clock))
            }
            _ => runner.clock_stands_in_time(layer, *clock),
        }
    })
}

fn said(action: LaunchAction) -> &'static str {
    match action {
        PauseLayer => "paused",
        PauseBehavior => "behavior paused",
        PauseScan => "scan paused",
        RestartLayer => "restarted",
        RestartBehavior => "behavior restarted",
        RestartScan => "scan restarted",
        SyncLayer => "in time",
        SyncBehavior => "behavior in time",
        SyncScan => "scan in time",
    }
}

#[test]
fn every_action_comes_at_launch_at_from_every_control() {
    let routes: [(&str, Route); 3] = [("page", tap), ("Aux", aux), ("Faders", fader)];
    for (route, press) in routes {
        for at in LaunchAt::ALL {
            for action in LaunchAction::ALL {
                for layer in LAYERS {
                    let mut runner = playing();
                    if !runner.launch_applies(action, layer) {
                        assert!(action.parts() == [LayerClock::Line] && layer != SCAN);
                        continue;
                    }
                    set_launch_at(&mut runner, at);
                    let step = u64::from(STEPS[layer]);
                    run_to(&mut runner, 100);
                    if action.wire_name().starts_with("sync") {
                        put_off_time(&mut runner, layer);
                    }
                    run_to(&mut runner, 101);
                    let due = match at {
                        Step => 102_u64.next_multiple_of(step),
                        Beat => 120,
                        Bar => 192,
                    };
                    press(&mut runner, action, layer);
                    let case = format!("{route}, {action:?} on L{} at {at:?}", layer + 1);
                    let wait = format!("L{} waits for {}", layer + 1, at.wire_name());
                    assert_eq!(toast(&runner), wait, "{case}");
                    assert!(runner.launch_waits(action, layer), "{case}");
                    run_to(&mut runner, due - 1);
                    assert!(!has_landed(&runner, action, layer), "{case}: early");
                    run_to(&mut runner, due);
                    assert!(has_landed(&runner, action, layer), "{case}: late");
                    // On a layer with one part every action is for the whole layer.
                    let said = match said(action) {
                        said if layer == SCAN => said,
                        said => said.trim_start_matches("behavior "),
                    };
                    let expected = format!("L{} {said}", layer + 1);
                    assert_eq!(toast(&runner), expected, "{case}");
                    assert_eq!(runner.play_live.waiting_presses, NOTHING, "{case}");
                    for other in LAYERS.into_iter().filter(|other| *other != layer) {
                        assert!(in_time(&runner, other), "{case}");
                        assert!(!paused(&runner, other), "{case}");
                    }
                }
            }
        }
    }
}

/// `step` is the next multiple of the part's own step from the song's start, wherever the layer itself
/// steps, and also for a part that is paused; a press for the whole layer takes each part at its own.
#[test]
fn a_step_counts_from_the_song_for_each_part() {
    let mut runner = playing();
    runner.layers[SCAN].link.scan_unit = "1/4".into();
    runner.refresh_all_layer_links();
    set_launch_at(&mut runner, Beat);
    run_to(&mut runner, 20);
    tap_and_land(&mut runner, RestartLayer, SCAN);
    run_to(&mut runner, 100);
    set_launch_at(&mut runner, Step);
    tap(&mut runner, PauseLayer, SCAN);
    let parts =
        |runner: &NativeRunner| LayerClock::ALL.map(|clock| part_paused(runner, SCAN, clock));
    run_to(&mut runner, 107);
    assert_eq!(parts(&runner), [false; 2]);
    run_to(&mut runner, 108);
    assert_eq!(parts(&runner), [true, false], "1/8 for the behavior");
    run_to(&mut runner, 120);
    assert_eq!(parts(&runner), [true; 2], "1/4 for the scan");
    run_to(&mut runner, 133);
    tap(&mut runner, PauseLayer, SCAN);
    run_to(&mut runner, 143);
    assert_eq!(parts(&runner), [true; 2]);
    run_to(&mut runner, 144);
    assert_eq!(parts(&runner), [false; 2]);
}

/// A layer restarted anywhere plays from there what it plays from Play.
#[test]
fn a_restarted_layer_starts_like_play_wherever_it_starts() {
    for layer in LAYERS {
        for (at, pulse) in [(Step, 101), (Beat, 97), (Bar, 100)] {
            let mut runner = playing();
            set_launch_at(&mut runner, at);
            run_to(&mut runner, pulse);
            tap(&mut runner, RestartLayer, layer);
            let mut downbeat = Vec::new();
            while waits(&runner, layer) {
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

/// Restart Scan starts the line over and leaves the behavior, which Restart Behavior starts over
/// under a line that goes on.
#[test]
fn each_restart_starts_only_its_part_over() {
    let make = || {
        let mut runner = playing();
        set_menu_enum(&mut runner, "layers.1.link.scanMode", "scanning");
        set_launch_at(&mut runner, Beat);
        run_to(&mut runner, 41);
        runner
    };
    for action in [RestartScan, RestartBehavior] {
        let [mut runner, mut twin] = [make(), make()];
        tap(&mut runner, action, WORLD);
        for one in [&mut runner, &mut twin] {
            run_to(one, 48);
        }
        let mut fresh = band();
        press_play(&mut fresh);
        for pulse in 0..200 {
            let ours = place(&runner, WORLD);
            let case = format!("{action:?}, {pulse}");
            if action == RestartScan {
                assert_eq!(ours.0, place(&twin, WORLD).0, "{case}: the world");
                assert_eq!(ours.1[0] % GRID_WIDTH, pulse / 12 % GRID_WIDTH, "{case}");
            } else {
                assert_eq!(ours.0, place(&fresh, WORLD).0, "{case}: the world");
                assert_eq!(ours.1, place(&twin, WORLD).1, "{case}: the line");
            }
            for one in [&mut runner, &mut twin, &mut fresh] {
                internal_pulses(one, 1);
            }
        }
    }
}

/// Launch At counts the song's beats and bars, wherever the layer started.
#[test]
fn a_restarted_layer_still_answers_on_the_songs_bar() {
    let mut runner = playing();
    set_launch_at(&mut runner, Beat);
    run_to(&mut runner, 20);
    tap(&mut runner, RestartLayer, SCAN);
    run_to(&mut runner, 30);
    set_launch_at(&mut runner, Bar);
    tap(&mut runner, PauseLayer, SCAN);
    run_to(&mut runner, 95);
    assert!(!paused(&runner, SCAN));
    run_to(&mut runner, 96);
    assert!(paused(&runner, SCAN));
}

/// Swing and pulses read many at once change neither when an action comes nor what plays.
#[test]
fn swung_and_coarse_pulses_land_every_action_the_same() {
    for swing in [(1, 1), (7, 1), (2, 1)] {
        for at in LaunchAt::ALL {
            for action in LaunchAction::ALL {
                let run = |batch: u32| {
                    let mut runner = band();
                    (runner.transport.swing_a, runner.transport.swing_b) = swing;
                    set_launch_at(&mut runner, at);
                    press_play(&mut runner);
                    run_to(&mut runner, 48);
                    put_off_time(&mut runner, SCAN);
                    tap_with_all(&mut runner, action, SCAN);
                    let mut heard = Vec::new();
                    for _ in 0..240 / batch {
                        heard.extend(musical_note_ons(&internal_pulses(&mut runner, batch)));
                    }
                    let places = LAYERS.map(|layer| place(&runner, layer));
                    (heard, runner.transport.layer_clocks, places)
                };
                let fine = run(1);
                assert!(!fine.0.is_empty() || (action, at) == (PauseLayer, Step));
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

/// L1 with every tile of its first two columns lit, its behavior on 1/8 and its line on 1/2.
fn slow_line() -> NativeRunner {
    let mut runner = band();
    let lit = (0..64).map(|tile| tile % 8 < 2).collect::<Vec<_>>();
    let state = json!({ "width": 8, "height": 8, "tiles": lit });
    let sequencer = platform_core::get_native_behavior("sequencer").unwrap();
    runner
        .replace_layer_engine_with_config(SCAN, sequencer, Value::Null, Some(state))
        .unwrap();
    runner.layers[SCAN].link.scan_unit = "1/2".into();
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    press_play(&mut runner);
    set_launch_at(&mut runner, Step);
    run_to(&mut runner, 5);
    runner
}

/// Behavior and scan line never move each other: whatever comes to the behavior, the line holds its
/// notes, stays where it is and still knows what it read, so tiles still lit stay on without a strike
/// and the first dark column ends them.
#[test]
fn what_comes_to_the_behavior_leaves_the_scan_line_alone() {
    type Press = fn(&mut NativeRunner);
    let presses: [(&str, Press); 4] = [
        ("restart", |runner| tap(runner, RestartBehavior, SCAN)),
        ("pause", |runner| tap(runner, PauseBehavior, SCAN)),
        ("sync", |runner| tap(runner, SyncBehavior, SCAN)),
        ("Restart Layer in Build", |runner| {
            runner.restart_layer(SCAN).unwrap();
        }),
    ];
    for (case, press) in presses {
        let mut runner = slow_line();
        let before = held_on(&runner, SCAN);
        assert!(before.len() > 1);
        press(&mut runner);
        run_to(&mut runner, 47);
        assert_eq!(held_on(&runner, SCAN), before, "{case}");
        let heard = run_to(&mut runner, 95);
        assert!(notes_of(&heard, SCAN).is_empty(), "{case}: struck again");
        assert_eq!(held_on(&runner, SCAN), before, "{case}: still lit");
        assert_eq!(place(&runner, SCAN).1[0] % GRID_WIDTH, 1, "{case}");
        run_to(&mut runner, 96);
        assert!(held_on(&runner, SCAN).is_empty(), "{case}: gone dark");
    }
}

/// A restart of one part leaves the steps of the other their times and places.
#[test]
fn a_restart_of_one_part_leaves_the_other_its_time() {
    for (action, other) in [
        (RestartScan, LayerClock::Behavior),
        (RestartBehavior, LayerClock::Line),
    ] {
        let [mut runner, mut twin] = [playing(), playing()];
        set_launch_at(&mut runner, Step);
        run_to(&mut runner, 30);
        run_to(&mut twin, 30);
        tap(&mut runner, action, SCAN);
        for _ in 0..150 {
            internal_pulses(&mut runner, 1);
            internal_pulses(&mut twin, 1);
            let next = [&runner, &twin].map(|one| one.next_step_pulse(SCAN, other));
            assert_eq!(next[0], next[1], "{action:?}");
            if other == LayerClock::Line {
                assert_eq!(place(&runner, SCAN).1, place(&twin, SCAN).1);
            }
        }
    }
}
