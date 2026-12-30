//! Recording into a loop that jumps, or stands on a paused layer.

use super::*;

/// A Looper of `length` steps, a step every 6 pulses, that records what the grid plays.
pub(super) fn recording(length: usize) -> NativeRunner {
    let mut runner = band();
    let config = json!({ "mode": "overdub", "lengthSteps": length });
    let looper = NativeBehavior::Looper;
    runner
        .replace_layer_engine_with_config(LOOPER, looper, config.clone(), None)
        .unwrap();
    runner.layers[LOOPER].behavior_config = config;
    runner.select_active_layer(LOOPER).unwrap();
    runner.layers[LOOPER].link.activate.slot = LOOPER;
    runner.refresh_all_layer_links();
    press_play(&mut runner);
    runner
}

pub(super) fn touch(runner: &mut NativeRunner, kind: &str) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": kind, "x": 6, "y": 5 }))
}

/// The steps the loop holds presses on, and those it holds releases on.
pub(super) fn recorded(runner: &NativeRunner) -> [Vec<usize>; 2] {
    let state = runner.layers[LOOPER].engine.serialized_state().unwrap();
    ["press", "release"].map(|kind| {
        let steps = state["steps"].as_array().unwrap().iter().enumerate();
        let of_kind = |step: &Value| {
            let events = step.as_array().unwrap().iter();
            events.filter(|event| event["kind"] == kind).count()
        };
        steps
            .flat_map(|(at, step)| std::iter::repeat_n(at, of_kind(step)))
            .collect()
    })
}

/// A key down while the loop jumps is recorded as long as it was down until then, and rings on
/// until the finger lets go.
#[test]
fn a_press_the_loop_jumps_under_keeps_the_length_it_had() {
    for (case, expected) in [
        ("lands", [vec![10], vec![16]]),
        ("syncs", [vec![3], vec![9]]),
    ] {
        let mut runner = recording(32);
        run_to(&mut runner, 40);
        if case == "lands" {
            tap_rate(&mut runner, 4, LOOPER, false);
        } else {
            set_launch_at(&mut runner, Step);
            tap(&mut runner, RestartLayer, LOOPER);
            run_to(&mut runner, 50);
            set_launch_at(&mut runner, Bar);
            tap(&mut runner, SyncLayer, LOOPER);
        }
        run_to(&mut runner, 62);
        touch(&mut runner, "grid_press");
        run_to(&mut runner, 126);
        assert_eq!(held_on(&runner, LOOPER).len(), 1, "{case}: cut short");
        touch(&mut runner, "grid_release");
        assert_eq!(recorded(&runner), expected, "{case}");
        run_to(&mut runner, 140);
        assert!(held_on(&runner, LOOPER).is_empty(), "{case}: hangs");
    }
}

/// A Looper whose steps are paused records no taps, as all would land on the step it waits on; a pad
/// pressed before the pause gets its end there.
#[test]
fn a_paused_loop_records_only_the_end_of_a_press_it_has() {
    for action in [PauseLayer, PauseBehavior] {
        for holds in [false, true] {
            let mut runner = recording(32);
            run_to(&mut runner, 38);
            if holds {
                touch(&mut runner, "grid_press");
            }
            tap_and_land(&mut runner, action, LOOPER);
            assert_eq!(runner.transport.current_ppqn_pulse, 42);
            if holds {
                run_to(&mut runner, 50);
                touch(&mut runner, "grid_release");
            }
            for beat in [74, 98] {
                run_to(&mut runner, beat);
                let heard = touch(&mut runner, "grid_press");
                assert_eq!(notes_of(&heard, LOOPER).len(), 1, "{action:?}: silent");
                run_to(&mut runner, beat + 7);
                touch(&mut runner, "grid_release");
                assert!(held_on(&runner, LOOPER).is_empty(), "{action:?}: hangs");
            }
            let expected = match holds {
                true => [vec![6], vec![7]],
                false => [vec![], vec![]],
            };
            assert_eq!(recorded(&runner), expected, "{action:?}, held {holds}");
            tap_and_land(&mut runner, action, LOOPER);
            internal_pulses(&mut runner, 200);
            assert_eq!(recorded(&runner), expected, "{action:?}, held {holds}");
        }
    }
}

/// A pad tapped just ahead of the step where its loop lands, restarts or syncs sounded for
/// that step: it is recorded there and not struck again, and no note is left.
#[test]
fn a_press_ahead_of_a_jump_is_recorded_where_it_sounded() {
    for (case, tap_at, jump, step) in [
        ("lands", 93, 96, 3),
        ("restarts", 57, 60, 0),
        ("syncs", 93, 96, 1),
    ] {
        for held in [false, true] {
            let mut runner = recording(5);
            // The loop steps every 6 pulses until then.
            match case {
                "lands" => {
                    run_to(&mut runner, 40);
                    tap_rate(&mut runner, 4, LOOPER, false);
                }
                "syncs" => {
                    run_to(&mut runner, 40);
                    set_launch_at(&mut runner, Step);
                    tap(&mut runner, RestartLayer, LOOPER);
                    run_to(&mut runner, 80);
                    set_launch_at(&mut runner, Bar);
                    tap(&mut runner, SyncLayer, LOOPER);
                }
                _ => {}
            }
            run_to(&mut runner, tap_at);
            let press = |runner: &mut NativeRunner, kind: &str| {
                device_input(runner, json!({ "type": kind, "x": 6, "y": 5 }))
            };
            let heard = press(&mut runner, "grid_press");
            assert_eq!(notes_of(&heard, LOOPER).len(), 1, "{case}");
            if !held {
                press(&mut runner, "grid_release");
            }
            if case == "restarts" {
                runner.restart_layer(LOOPER).unwrap();
            }
            let case = format!("{case}, held {held}");
            let heard = run_to(&mut runner, jump);
            assert!(notes_of(&heard, LOOPER).is_empty(), "{case}: struck again");
            if held {
                run_to(&mut runner, jump + 2);
                press(&mut runner, "grid_release");
            }
            let state = runner.layers[LOOPER].engine.serialized_state().unwrap();
            let on = state["steps"].as_array().unwrap().iter().position(|step| {
                let events = step.as_array().unwrap();
                events.iter().any(|event| event["kind"] == "press")
            });
            assert_eq!(on, Some(step), "{case}");
            run_to(&mut runner, 400);
            let released = (0..60).any(|_| {
                internal_pulses(&mut runner, 1);
                held_on(&runner, LOOPER).is_empty()
            });
            assert!(released, "{case}: a note hangs");
        }
    }
}

/// A second tap of the pad in the pause, behind one just ahead of the step, stays on its step, its
/// release too, where the loop restarts and takes the first one along.
#[test]
fn a_second_tap_in_the_pause_keeps_its_own_release() {
    let mut runner = recording(32);
    run_to(&mut runner, 93);
    touch(&mut runner, "grid_press");
    touch(&mut runner, "grid_release");
    play_key(&mut runner);
    touch(&mut runner, "grid_press");
    touch(&mut runner, "grid_release");
    tap(&mut runner, RestartBehavior, LOOPER);
    assert_eq!(recorded(&runner), [vec![0, 16], vec![1, 17]]);
}

/// A tap just ahead of a step, let go only once the transport is paused, moves whole with a loop
/// that restarts there and stays as short as it was; without a restart it stays on its step.
#[test]
fn a_tap_ahead_let_go_in_a_pause_goes_whole_with_the_restart() {
    for (restarts, step) in [(true, 0), (false, 16)] {
        let mut runner = recording(32);
        run_to(&mut runner, 93);
        touch(&mut runner, "grid_press");
        play_key(&mut runner);
        assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
        touch(&mut runner, "grid_release");
        if restarts {
            tap(&mut runner, RestartBehavior, LOOPER);
        }
        assert_eq!(
            recorded(&runner),
            [vec![step], vec![step + 1]],
            "restarts {restarts}"
        );
    }
}
