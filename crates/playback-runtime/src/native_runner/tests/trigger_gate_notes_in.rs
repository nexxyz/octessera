//! A closing Trigger Gate never touches Notes In keys: a key held down keeps sounding, and keeps
//! arpeggiating, until its own key-up, on Shift+Fn, the Trigger Gate page and the Mode row alike,
//! and a new key plays while the gate is shut. A finger's key still goes.

use super::midi_note_in::{audio, keyboard_runner, send_note};
use super::*;

fn note_offs(messages: &[RunnerMessage]) -> Vec<u8> {
    audio(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOff { note, .. } => Some(note),
            _ => None,
        })
        .collect()
}

fn note_ons(messages: &[RunnerMessage]) -> Vec<u8> {
    audio(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some(note),
            _ => None,
        })
        .collect()
}

fn close_by_shift_fn(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(
        runner,
        json!({ "type": "button_combined_modifier", "pressed": true }),
    );
    let mut out = device_input(runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    out.extend(device_input(
        runner,
        json!({ "type": "grid_release", "x": 0, "y": 0 }),
    ));
    out.extend(device_input(
        runner,
        json!({ "type": "button_combined_modifier", "pressed": false }),
    ));
    out
}

fn close_by_menu(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let key = "layers.0.link.triggerProbabilityMode";
    runner.menu.set_enum_value_for_key(key, "zero");
    runner.apply_or_schedule_menu_key(key).unwrap();
    runner.messages_without_snapshot().unwrap()
}

#[test]
fn a_held_notes_in_key_outlasts_a_closing_gate_until_its_key_up() {
    for close in [close_by_shift_fn, close_by_menu] {
        let mut runner = keyboard_runner("keys");
        runner.transport.transport = RuntimeTransportState::Playing;
        assert_eq!(note_ons(&send_note(&mut runner, [0x90, 60, 100])), [60]);
        let closed = close(&mut runner);
        assert_eq!(
            runner.layers[0].link.trigger_probability_mode,
            TriggerProbabilityMode::Zero
        );
        assert!(note_offs(&closed).is_empty(), "{closed:?}");
        assert_eq!(note_ons(&send_note(&mut runner, [0x90, 64, 100])), [64]);
        assert_eq!(note_offs(&send_note(&mut runner, [0x80, 60, 0])), [60]);
        assert_eq!(note_offs(&send_note(&mut runner, [0x80, 64, 0])), [64]);
    }
}

#[test]
fn a_finger_key_still_ends_when_the_gate_closes() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.live_slot = 0;
    send_note(&mut runner, [0x90, 60, 100]);
    let down = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 3 }));
    let finger = note_ons(&down);
    assert_eq!(finger.len(), 1, "{down:?}");
    let closed = close_by_menu(&mut runner);
    assert_eq!(note_offs(&closed), finger, "only the finger's key ends");
}

#[test]
fn a_held_notes_in_key_keeps_arpeggiating_through_a_closing_gate() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.arp.mode = ArpMode::Up;
    send_note(&mut runner, [0x90, 60, 100]);
    internal_pulses(&mut runner, 24);
    close_by_menu(&mut runner);
    let turns = note_ons(&internal_pulses(&mut runner, 48));
    assert!(
        !turns.is_empty() && turns.iter().all(|note| *note == 60),
        "{turns:?}"
    );
    send_note(&mut runner, [0x80, 60, 0]);
    internal_pulses(&mut runner, 24);
    assert!(note_ons(&internal_pulses(&mut runner, 48)).is_empty());
}
