//! Steps of several layers caught up in one pulse step, as a late catch-up or a batched external
//! clock read brings them, play what they play one pulse at a time, in the same order.

use super::scan_events::{scan_layer, scan_runner, set_actions};
use super::step_drains::layer_link_on_x;
use super::step_landing::pulse_by_pulse;
use super::*;

const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

/// Layer 0 as `scan_runner` sets it up with `lit` and `ON_OFF`, and layer 1 a Sequencer scanning
/// `lit_one` with `actions`.
fn two_scans(lit: &[usize], lit_one: &[usize], actions: [TriggerAction; 3]) -> NativeRunner {
    let mut runner = scan_runner("hold", lit);
    set_actions(&mut runner, 0, ON_OFF);
    runner.select_active_layer(1).unwrap();
    runner
        .replace_layer_engine_with_config(1, NativeBehavior::Sequencer, Value::Null, None)
        .unwrap();
    scan_layer(&mut runner, 1);
    set_actions(&mut runner, 1, actions);
    for x in lit_one {
        grid_tap(&mut runner, *x, 2);
    }
    runner.select_active_layer(0).unwrap();
    runner
}

/// Two scans on their own instruments, each moving the other layer's Root from its X: steps of
/// both layers in one pulse step play what they play one pulse at a time, each step's Root move
/// landing before the other layer's next step and not before its step at the same pulse,
/// whichever layer moves which.
#[test]
fn steps_of_two_layers_in_one_pulse_step_play_as_one_pulse_at_a_time() {
    let played = |batched: bool| {
        let mut runner = two_scans(&[3, 5, 6, 7], &[2, 4, 5, 6], ON_OFF);
        let link = &mut runner.layers[1].link;
        (link.activate_slot, link.stable_slot, link.deactivate_slot) = (1, 1, 1);
        let roots = ["C", "D", "E", "F", "G", "A", "B", "C#"];
        layer_link_on_x(&mut runner, 0, 1, "pitch.root", &roots);
        layer_link_on_x(&mut runner, 1, 0, "pitch.root", &roots);
        let step_pulses = runner.step_pulses_for_layer(0);
        let mut played = Vec::new();
        for _ in 0..4 {
            let messages = if batched {
                internal_pulses(&mut runner, 2 * step_pulses)
            } else {
                (0..2)
                    .flat_map(|_| internal_pulses(&mut runner, step_pulses))
                    .collect()
            };
            played.extend(routed_events(&messages, false));
        }
        played.extend(routed_events(
            &internal_pulses(&mut runner, 3 * step_pulses),
            false,
        ));
        format!("{played:?}")
    };
    assert_eq!(played(true), played(false));
}

/// Layer 0 strikes a Hold note at its first 1/32 step, and layer 1, stepping at 1/16, ends it
/// with a note-off at its first step, the pulse of layer 0's second: read in one batch, the
/// note-off still comes after the strike, as one pulse at a time, so the note ends.
#[test]
fn a_later_steps_release_in_one_batch_ends_an_earlier_steps_press() {
    let played = |batched: bool| {
        let all = [0, 1, 2, 3, 4, 5, 6, 7];
        let off = [
            TriggerAction::NoteOff,
            TriggerAction::None,
            TriggerAction::None,
        ];
        let mut runner = two_scans(&all, &all, off);
        runner.layers[0].link.scan_unit = "1/32".into();
        let pulses = runner.step_pulses_for_layer(1);
        assert_eq!(pulses, 2 * runner.step_pulses_for_layer(0));
        let mut played = Vec::new();
        for _ in 0..4 {
            let messages = if batched {
                internal_pulses(&mut runner, pulses)
            } else {
                pulse_by_pulse(&mut runner, pulses)
            };
            played.extend(routed_events(&messages, false));
        }
        (format!("{played:?}"), runner.held_keys.held_count())
    };
    let one_at_a_time = played(false);
    assert!(one_at_a_time.0.contains("NoteOff"), "{}", one_at_a_time.0);
    assert_eq!(one_at_a_time.1, 0, "{}", one_at_a_time.0);
    assert_eq!(played(true), one_at_a_time);
}
