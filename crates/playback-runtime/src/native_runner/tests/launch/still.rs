//! Paused and frozen layers.

use super::*;

fn stop_at_once(runner: &mut NativeRunner, action: LaunchAction, layer: usize) {
    set_launch_at(runner, Step);
    tap(runner, action, layer);
    while runner.play_live.launch[layer].waiting != Default::default() {
        internal_pulses(runner, 1);
    }
}

/// A paused layer's world and line stand still and it plays nothing; resumed, what it counts is
/// where it would be, on the step grid.
#[test]
fn a_resumed_layer_is_where_it_would_be_without_the_pause() {
    for layer in LAYERS {
        for frozen_too in [false, true] {
            let mut runner = playing();
            let mut twin = playing();
            run_to(&mut runner, 40);
            stop_at_once(&mut runner, Pause, layer);
            let case = format!("L{}, frozen {frozen_too}", layer + 1);
            assert_eq!(held_on(&runner, layer), Vec::<u8>::new(), "{case}");
            if frozen_too {
                stop_at_once(&mut runner, Freeze, layer);
            }
            let still = place(&runner, layer);
            let heard = run_to(&mut runner, 203);
            assert!(notes_of(&heard, layer).is_empty(), "{case}");
            assert_eq!(place(&runner, layer).0, still.0, "{case}");
            assert_eq!(place(&runner, layer).1, still.1, "{case}");
            stop_at_once(&mut runner, Pause, layer);
            assert_eq!(toast(&runner), format!("L{} playing", layer + 1));
            if frozen_too {
                run_to(&mut runner, 230);
                stop_at_once(&mut runner, Freeze, layer);
                assert_eq!(toast(&runner), format!("L{} unfrozen", layer + 1));
            }
            let now = runner.transport.current_ppqn_pulse;
            run_to(&mut twin, now);
            if layer == WORLD {
                // Life counts nothing, so it goes on from the generation it stood at.
                let mut earlier = playing();
                run_to(&mut earlier, 40);
                assert_ne!(place(&runner, layer).0, place(&twin, layer).0);
                assert!(runner.layer_is_in_time(layer));
                continue;
            }
            assert_same_from_here(&mut runner, &mut twin, layer, &case);
        }
    }
}

/// Only a scan with Change At at `step` goes on where it stopped.
#[test]
fn a_scan_at_step_goes_on_where_it_stopped() {
    let mut runner = playing();
    set_menu_enum(&mut runner, "layers.0.link.changeAt", "step");
    run_to(&mut runner, 40);
    stop_at_once(&mut runner, Pause, SCAN);
    let column = |runner: &NativeRunner| place(runner, SCAN).1[0] % GRID_WIDTH;
    assert_eq!(column(&runner), 3);
    run_to(&mut runner, 100);
    stop_at_once(&mut runner, Pause, SCAN);
    assert_eq!(runner.transport.current_ppqn_pulse, 108);
    assert_eq!(column(&runner), 4);
}

/// A frozen world gets no steps while its line plays on; presses reach it, and unfrozen what it
/// counts rejoins the line.
#[test]
fn a_frozen_grid_keeps_playing_and_takes_presses() {
    let mut runner = playing();
    let mut twin = playing();
    run_to(&mut runner, 40);
    stop_at_once(&mut runner, Freeze, SCAN);
    let heard = notes_of(&run_to(&mut runner, 144), SCAN).len();
    assert_eq!(heard, 8, "a pass of the diagonal");
    grid_tap(&mut runner, 5, 0);
    assert!(place(&runner, SCAN).0[5], "the press lights its tile");
    let heard = notes_of(&run_to(&mut runner, 240), SCAN).len();
    assert_eq!(heard, 9, "and plays with the line");
    grid_tap(&mut runner, 5, 0);
    stop_at_once(&mut runner, Freeze, SCAN);
    let now = runner.transport.current_ppqn_pulse;
    run_to(&mut twin, now);
    assert_same_from_here(&mut runner, &mut twin, SCAN, "unfrozen");

    for layer in [WORLD, LOOPER, PATTERN, PAGES] {
        let mut runner = playing();
        let mut twin = playing();
        run_to(&mut runner, 40);
        stop_at_once(&mut runner, Freeze, layer);
        let still = place(&runner, layer).0;
        run_to(&mut runner, 200);
        assert_eq!(place(&runner, layer).0, still, "L{}", layer + 1);
        stop_at_once(&mut runner, Freeze, layer);
        let now = runner.transport.current_ppqn_pulse;
        run_to(&mut twin, now);
        if layer != WORLD {
            let case = format!("L{} unfrozen", layer + 1);
            assert_same_from_here(&mut runner, &mut twin, layer, &case);
        }
    }
}

/// A paused and frozen layer starts over at a launch but stays paused and frozen; let go, it is
/// where the launch alone would have it.
#[test]
fn a_launch_leaves_a_layer_paused_and_frozen() {
    for layer in LAYERS.into_iter().filter(|layer| *layer != WORLD) {
        let mut runner = playing();
        run_to(&mut runner, 40);
        for action in [Pause, Freeze, Launch] {
            stop_at_once(&mut runner, action, layer);
        }
        let launched = runner.transport.layer_origins[layer];
        assert!(launched > 40);
        run_to(&mut runner, 150);
        let state = runner.play_live.launch[layer];
        assert!(state.paused && state.frozen);
        for action in [Freeze, Pause] {
            stop_at_once(&mut runner, action, layer);
        }
        let mut twin = playing();
        set_launch_at(&mut twin, Step);
        run_to(&mut twin, launched - 1);
        tap(&mut twin, Launch, layer);
        let now = runner.transport.current_ppqn_pulse;
        run_to(&mut twin, now);
        assert_eq!(twin.transport.layer_origins[layer], launched);
        assert_same_from_here(
            &mut runner,
            &mut twin,
            layer,
            &format!("L{} launched", layer + 1),
        );
    }
}

/// Restart Layer on a paused layer starts its world over and leaves its line in time.
#[test]
fn restart_layer_keeps_a_paused_layers_line_in_time() {
    let mut runner = playing();
    let mut twin = playing();
    run_to(&mut runner, 40);
    stop_at_once(&mut runner, Pause, SCAN);
    run_to(&mut runner, 100);
    runner.restart_layer(SCAN).unwrap();
    run_to(&mut runner, 150);
    stop_at_once(&mut runner, Pause, SCAN);
    let now = runner.transport.current_ppqn_pulse;
    run_to(&mut twin, now);
    assert_same_from_here(&mut runner, &mut twin, SCAN, "resumed");
}

/// Fn + Main turned steps a paused layer by hand, and says why it does not step a frozen one.
#[test]
fn a_single_step_plays_a_paused_layer_and_not_a_frozen_one() {
    let mut runner = playing();
    run_to(&mut runner, 40);
    stop_at_once(&mut runner, Pause, SCAN);
    play_key(&mut runner);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    let single_step = |runner: &mut NativeRunner| {
        held(runner, "button_fn", |runner| {
            turn_main(runner, 1);
        });
    };
    let before = place(&runner, SCAN).1;
    single_step(&mut runner);
    let after = place(&runner, SCAN).1;
    assert_ne!(after, before);
    play_key(&mut runner);
    stop_at_once(&mut runner, Freeze, SCAN);
    play_key(&mut runner);
    single_step(&mut runner);
    assert_eq!(toast(&runner), "L1 is frozen");
    assert_eq!(place(&runner, SCAN).1, after);
}
