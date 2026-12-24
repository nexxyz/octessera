//! Where a Looper's playhead stands after its layer or patch changed under it.

use super::taps::hold_looper;
use super::*;

/// A four-step loop with one press on step 0, its playhead on step 2.
fn recorded_loop() -> NativeRunner {
    let mut runner = hold_looper(4);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    pulse_step(&mut runner);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    while looper_mode_and_step(&runner).1 != 2 {
        pulse_step(&mut runner);
    }
    runner
}

/// The playhead's step before each of the next six layer steps, and whether that step struck.
fn next_steps(runner: &mut NativeRunner) -> Vec<(usize, bool)> {
    (0..6)
        .map(|_| {
            let at = looper_mode_and_step(runner).1;
            let messages = internal_pulses(runner, 12);
            (at, !musical_note_ons(&messages).is_empty())
        })
        .collect()
}

/// The six steps of a loop whose press lies on step 0, from step `first`.
fn replay_from(first: usize) -> Vec<(usize, bool)> {
    (first..first + 6)
        .map(|step| (step % 4, step % 4 == 0))
        .collect()
}

#[test]
fn the_loop_plays_on_from_its_step_after_a_layer_switch() {
    let mut runner = recorded_loop();
    runner.switch_active_engine(1).unwrap();
    pulse_step(&mut runner);
    runner.switch_active_engine(0).unwrap();
    assert_eq!(next_steps(&mut runner), replay_from(3));
}

#[test]
fn a_patch_load_starts_the_loop_at_its_first_step() {
    let mut runner = recorded_loop();
    let patch = runner.patch_payload().unwrap();
    runner.apply_patch_payload_preserving_device(patch).unwrap();
    assert_eq!(looper_mode_and_step(&runner), ("overdub".into(), 0));
    super::super::midi_note_in::press_play(&mut runner);
    assert_eq!(next_steps(&mut runner), replay_from(1));
}

/// A config applied over a playing Looper takes the step the config holds, wrapped into its
/// Length, else the first one; the playing loop's own step is no part of it.
#[test]
fn a_full_config_load_starts_the_loop_at_the_step_it_holds() {
    for (step_index, length, first) in [
        (Value::Null, 4, 0),
        (json!(3), 4, 3),
        (json!(3), 2, 1),
        (json!("x"), 4, 0),
    ] {
        let mut runner = recorded_loop();
        let mut config = runner.config_payload();
        let build = &mut config["runtimeConfig"]["layers"][0]["build"];
        build["savedState"]["stepIndex"] = step_index.clone();
        build["looper"]["lengthSteps"] = json!(length);
        runner.apply_config_payload(config).unwrap();
        assert_eq!(
            looper_mode_and_step(&runner).1,
            first,
            "step {step_index}, Length {length}"
        );
        assert_eq!(runner.active_layer().behavior_config["lengthSteps"], length);
        if length == 4 {
            assert_eq!(next_steps(&mut runner), replay_from(first));
        }
    }
}

#[test]
fn a_behavior_change_and_back_starts_an_empty_loop_at_its_first_step() {
    let mut runner = recorded_loop();
    select_behavior(&mut runner, "life");
    pulse_step(&mut runner);
    select_behavior(&mut runner, "looper");
    let silent = (0..6).map(|step| (step % 4, false)).collect::<Vec<_>>();
    assert_eq!(next_steps(&mut runner), silent);
}
