//! Taps overdubbed on a Hold instrument replay as the taps they were.

use super::*;

pub(super) fn hold_looper(length: usize) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "looper".into(),
        behavior_config: json!({ "mode": "overdub", "lengthSteps": length }),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    super::super::midi_note_in::press_play(&mut runner);
    runner
}

fn tap(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<String> {
    let mut played = words(
        &device_input(runner, json!({ "type": "grid_press", "x": x, "y": y })),
        false,
    );
    played.extend(words(
        &device_input(runner, json!({ "type": "grid_release", "x": x, "y": y })),
        false,
    ));
    played
}

fn ons(words: &[String]) -> usize {
    words.iter().filter(|word| word.starts_with('+')).count()
}

/// Taps on one tile on two steps in a row replay as two notes, not one long one.
#[test]
fn taps_on_one_tile_on_consecutive_steps_replay_as_two_notes() {
    let mut runner = hold_looper(4);
    tap(&mut runner, 2, 3);
    pulse_step(&mut runner);
    let live = tap(&mut runner, 2, 3);
    assert_eq!(ons(&live), 1, "{live:?}");
    let rest = words(&internal_pulses(&mut runner, 24), false);
    assert_eq!(ons(&rest), 0, "steps 3 and 4: {rest:?}");

    let pass = words(&internal_pulses(&mut runner, 24), false);
    let note = live[0].clone();
    let off = note.replace('+', "-");
    assert_eq!(pass, [note.clone(), off, note], "the next pass");
}

/// At Length 1 a recorded tap plays on every pass, each hit ending the one before.
#[test]
fn a_tap_at_length_one_plays_every_pass() {
    let mut runner = hold_looper(1);
    let live = tap(&mut runner, 2, 3);
    assert_eq!(ons(&live), 1, "{live:?}");
    let (on, off) = (live[0].clone(), live[0].replace('+', "-"));
    assert_eq!(
        words(&internal_pulses(&mut runner, 12), false),
        std::slice::from_ref(&on)
    );
    for pass in 1..4 {
        let played = words(&internal_pulses(&mut runner, 12), false);
        assert_eq!(played, [off.clone(), on.clone()], "pass {pass}");
    }
}

/// At Length 2 taps on both steps wrap onto each other and still play a hit on every step.
#[test]
fn taps_on_both_steps_of_a_length_two_loop_hit_on_every_step() {
    let mut runner = hold_looper(2);
    let live = tap(&mut runner, 2, 3);
    pulse_step(&mut runner);
    tap(&mut runner, 2, 3);
    let (on, off) = (live[0].clone(), live[0].replace('+', "-"));
    assert_eq!(
        words(&internal_pulses(&mut runner, 12), false),
        std::slice::from_ref(&on)
    );
    for step in 1..5 {
        let played = words(&internal_pulses(&mut runner, 12), false);
        assert_eq!(played, [off.clone(), on.clone()], "step {step}");
    }
}

/// Clear Loop with a pad down in Overdub: letting go records no release into the empty loop.
#[test]
fn clear_loop_with_a_pad_held_records_no_release() {
    let mut runner = hold_looper(4);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    runner.menu.open_labels(&["Build", "L1: looper"]);
    runner.menu.select_label("Clear Loop");
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    pulse_step(&mut runner);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    let steps = runner.active_engine().serialized_state().unwrap()["steps"].clone();
    assert_eq!(steps, json!([[], [], [], []]));
}

/// A finger down since before punching in records no release, so the loop does not cut an
/// earlier note on that tile every pass.
#[test]
fn a_tile_held_through_punch_in_records_no_lone_release() {
    let mut runner = hold_looper(4);
    tap(&mut runner, 2, 3);
    punch(&mut runner);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    pulse_step(&mut runner);
    punch(&mut runner);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    let steps = runner.active_engine().serialized_state().unwrap()["steps"].clone();
    let tile = platform_core::grid_index(2, 3);
    assert_eq!(
        steps,
        json!([
            [{ "tile": tile, "kind": "press" }],
            [{ "tile": tile, "kind": "release" }],
            [],
            [],
        ])
    );
}

fn punch(runner: &mut NativeRunner) {
    runner.menu.open_labels(&["Build", "L1: looper"]);
    runner.menu.select_label("Punch In/Out");
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
}
