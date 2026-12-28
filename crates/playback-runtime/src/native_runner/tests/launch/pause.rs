//! Pause: a layer, its behavior or its scan stands still, and goes on exactly where it stopped.

use super::*;

/// What a pause stops of `layer`: the parts it has of those `action` pauses.
fn stopped(runner: &NativeRunner, action: LaunchAction, layer: usize) -> Vec<LayerClock> {
    let parts = action.parts().iter().copied();
    parts
        .filter(|clock| runner.layer_has_part(layer, *clock))
        .collect()
}

/// Paused for however long, a layer plays afterwards what one that never paused plays, that much
/// later, and is out of time then unless it stood still for whole bars.
#[test]
fn a_paused_layer_goes_on_exactly_where_it_stopped() {
    for layer in LAYERS {
        for (stops, goes_on) in [(40, 100), (47, 203), (52, 59)] {
            let mut runner = playing();
            let mut twin = playing();
            run_to(&mut runner, stops);
            tap_and_land(&mut runner, PauseLayer, layer);
            let case = format!("L{}, {stops} to {goes_on}", layer + 1);
            assert_eq!(toast(&runner), format!("L{} paused", layer + 1));
            let stood_at = runner.transport.current_ppqn_pulse;
            assert_eq!(held_on(&runner, layer), Vec::<u8>::new(), "{case}");
            let still = place(&runner, layer);
            let heard = run_to(&mut runner, goes_on.max(stood_at));
            assert!(notes_of(&heard, layer).is_empty(), "{case}");
            assert_eq!(place(&runner, layer), still, "{case}");
            set_launch_at(&mut runner, Beat);
            tap_and_land(&mut runner, PauseLayer, layer);
            assert_eq!(toast(&runner), format!("L{} playing", layer + 1));
            let shift = runner.transport.current_ppqn_pulse - stood_at;
            if !shift.is_multiple_of(u64::from(STEPS[layer])) {
                assert!(!in_time(&runner, layer), "{case}: {shift} pulses");
            }
            run_to(&mut twin, stood_at);
            assert_same_from_here(&mut runner, &mut twin, layer, &case);
        }
    }
}

/// The two parts pause by themselves: with its behavior paused a scan line reads the tiles as they
/// stand, and with its scan paused the behavior moves on in silence.
#[test]
fn each_part_pauses_by_itself() {
    for (action, moves) in [(PauseBehavior, false), (PauseScan, true)] {
        let mut runner = playing();
        runner.layers[WORLD].link.scan_mode = ScanMode::Scanning;
        scan_every_lit_step(&mut runner.layers[WORLD].link);
        runner.refresh_all_layer_links();
        run_to(&mut runner, 40);
        tap_and_land(&mut runner, action, WORLD);
        assert!(!paused(&runner, WORLD));
        let part = stopped(&runner, action, WORLD);
        assert!(part_paused(&runner, WORLD, part[0]));
        let (tiles, line, _) = place(&runner, WORLD);
        let heard = run_to(&mut runner, 41 + 96);
        let now = place(&runner, WORLD);
        assert_eq!(now.0 != tiles, moves, "{action:?}: the world");
        assert_eq!(now.1 == line, moves, "{action:?}: the line");
        assert_eq!(notes_of(&heard, WORLD).is_empty(), moves, "{action:?}");
        run_to(&mut runner, 143);
        assert_eq!(place(&runner, WORLD).1 != line, !moves, "{action:?}");
    }
}

/// Pause Layer pauses what still runs, and lets both go on once both are paused.
#[test]
fn pause_layer_follows_its_two_parts() {
    let both =
        |runner: &NativeRunner| LayerClock::ALL.map(|clock| part_paused(runner, SCAN, clock));
    for one in [PauseBehavior, PauseScan] {
        let mut runner = playing();
        run_to(&mut runner, 10);
        tap_and_land(&mut runner, one, SCAN);
        assert_eq!(both(&runner), [one == PauseBehavior, one == PauseScan]);
        tap_and_land(&mut runner, PauseLayer, SCAN);
        assert_eq!(both(&runner), [true; 2]);
        tap_and_land(&mut runner, PauseLayer, SCAN);
        assert_eq!(both(&runner), [false; 2]);
        tap_and_land(&mut runner, PauseBehavior, SCAN);
        tap_and_land(&mut runner, PauseScan, SCAN);
        assert!(paused(&runner, SCAN));
        tap_and_land(&mut runner, one, SCAN);
        assert_eq!(both(&runner), [one != PauseBehavior, one != PauseScan]);
    }
}

/// A Sequencer with its behavior paused turns no page and takes edits, which its line plays.
#[test]
fn a_paused_grid_keeps_playing_and_takes_presses() {
    let mut runner = playing();
    run_to(&mut runner, 40);
    tap_and_land(&mut runner, PauseBehavior, SCAN);
    let heard = notes_of(&run_to(&mut runner, 144), SCAN).len();
    assert_eq!(heard, 8, "a pass of the diagonal");
    grid_tap(&mut runner, 5, 0);
    assert!(place(&runner, SCAN).0[5], "the press lights its tile");
    let heard = notes_of(&run_to(&mut runner, 240), SCAN).len();
    assert_eq!(heard, 9, "and plays with the line");
}

/// Restart and Sync wake what they act on; a restart of the other part leaves it paused.
#[test]
fn restart_and_sync_wake_what_they_act_on() {
    for action in LaunchAction::ALL.into_iter().skip(3) {
        let mut runner = playing();
        run_to(&mut runner, 40);
        tap_and_land(&mut runner, PauseLayer, SCAN);
        run_to(&mut runner, 70);
        tap_and_land(&mut runner, action, SCAN);
        for clock in LayerClock::ALL {
            let wakes = action.parts().contains(&clock);
            assert_ne!(part_paused(&runner, SCAN, clock), wakes, "{action:?}");
        }
    }
}

/// Stop puts each part at the top and leaves it paused; woken, it starts from there.
#[test]
fn a_part_paused_over_stop_starts_from_the_top_when_it_wakes() {
    let mut runner = playing();
    run_to(&mut runner, 40);
    tap_and_land(&mut runner, PauseLayer, SCAN);
    held(&mut runner, "button_shift", play_key);
    assert!(paused(&runner, SCAN));
    press_play(&mut runner);
    let heard = run_to(&mut runner, 50);
    assert!(notes_of(&heard, SCAN).is_empty());
    tap_and_land(&mut runner, PauseLayer, SCAN);
    assert_eq!(runner.transport.current_ppqn_pulse, 60);
    let mut fresh = playing();
    assert_same_from_here(&mut runner, &mut fresh, SCAN, "woken");
}

/// Restart Layer in the Build menu leaves a layer paused and starts its world over.
#[test]
fn restart_layer_in_the_build_menu_leaves_a_pause() {
    let mut runner = playing();
    run_to(&mut runner, 40);
    tap_and_land(&mut runner, PauseLayer, SCAN);
    run_to(&mut runner, 100);
    runner.restart_layer(SCAN).unwrap();
    assert!(paused(&runner, SCAN));
    let heard = run_to(&mut runner, 150);
    assert!(notes_of(&heard, SCAN).is_empty());
}

/// Fn + Main turned steps what runs of a layer and says why nothing plays on one whose notes pause.
#[test]
fn a_single_step_moves_only_what_runs() {
    let single_step = |runner: &mut NativeRunner| {
        held(runner, "button_fn", |runner| {
            turn_main(runner, 1);
        });
    };
    for action in [PauseLayer, PauseScan, PauseBehavior] {
        let mut runner = playing();
        run_to(&mut runner, 40);
        tap_and_land(&mut runner, action, SCAN);
        play_key(&mut runner);
        assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
        let before = place(&runner, SCAN).1;
        let ticks = runner.transport.layer_clocks[SCAN].behavior.ticks;
        single_step(&mut runner);
        let stepped = action == PauseBehavior;
        assert_eq!(place(&runner, SCAN).1 != before, stepped, "{action:?}");
        assert_eq!(runner.transport.layer_clocks[SCAN].behavior.ticks, ticks);
        if !stepped {
            assert_eq!(toast(&runner), "L1 is paused");
        }
    }
}

/// Swing and pulses read many at once pause and wake a layer on the same place.
#[test]
fn a_pause_under_swing_goes_on_where_it_stopped() {
    for swing in [(7, 1), (2, 1)] {
        for (stops, goes_on) in [(30, 60), (30, 80)] {
            let make = || {
                let mut runner = band();
                (runner.transport.swing_a, runner.transport.swing_b) = swing;
                set_launch_at(&mut runner, Beat);
                press_play(&mut runner);
                run_to(&mut runner, stops);
                runner
            };
            let [mut runner, mut twin] = [make(), make()];
            tap_and_land(&mut runner, PauseLayer, SCAN);
            let stood_at = runner.transport.current_ppqn_pulse;
            run_to(&mut runner, goes_on);
            tap_and_land(&mut runner, PauseLayer, SCAN);
            run_to(&mut twin, stood_at);
            assert_same_from_here(&mut runner, &mut twin, SCAN, &format!("{swing:?}"));
        }
    }
}
