//! Grid presses and keyboard notes land on the same Looper step: the nearest one while
//! playing, the one the playhead waits on while stopped.

use super::super::midi_note_in::{playing_looper, press_play, send_note, tile_notes};
use super::*;

const TILE: (usize, usize) = (2, 3);

fn note_ons(messages: &[RunnerMessage]) -> usize {
    messages
        .iter()
        .map(|message| match message {
            RunnerMessage::MusicalEvents { events } => events
                .iter()
                .filter(|event| matches!(event, platform_core::MusicalEvent::NoteOn { .. }))
                .count(),
            _ => 0,
        })
        .sum()
}

fn grid(runner: &mut NativeRunner, kind: &str) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": kind, "x": TILE.0, "y": TILE.1 }))
}

/// Plays a short press and release on the grid or the keyboard and returns the note-ons it
/// sounded live.
fn tap(runner: &mut NativeRunner, keyboard: bool, note: u8) -> usize {
    if keyboard {
        let played = note_ons(&send_note(runner, [0x90, note, 100]));
        send_note(runner, [0x80, note, 0]);
        played
    } else {
        let played = note_ons(&grid(runner, "grid_press"));
        grid(runner, "grid_release");
        played
    }
}

fn steps(runner: &NativeRunner) -> Value {
    runner.active_engine().serialized_state().unwrap()["steps"].clone()
}

fn tile_index(keyboard: bool, notes: &[u8]) -> usize {
    if keyboard {
        notes.iter().position(|played| *played == notes[0]).unwrap()
    } else {
        platform_core::grid_index(TILE.0, TILE.1)
    }
}

#[test]
fn a_tap_early_in_a_step_lands_on_that_step_and_replays_one_loop_later() {
    let notes = tile_notes();
    for keyboard in [false, true] {
        let mut runner = playing_looper();
        let tile = tile_index(keyboard, &notes);
        internal_pulses(&mut runner, 12);
        internal_pulses(&mut runner, 5);

        assert_eq!(tap(&mut runner, keyboard, notes[0]), 1, "sounds live");

        assert_eq!(
            steps(&runner),
            json!([
                [{ "tile": tile, "kind": "release" }],
                [{ "tile": tile, "kind": "press" }],
            ]),
            "keyboard {keyboard}: press on the sounding step 2, release after it"
        );
        assert_eq!(
            note_ons(&internal_pulses(&mut runner, 7)),
            0,
            "keyboard {keyboard}"
        );
        assert_eq!(
            note_ons(&internal_pulses(&mut runner, 12)),
            1,
            "keyboard {keyboard}: step 2 plays it at pulse 36"
        );
    }
}

#[test]
fn a_tap_late_in_a_step_lands_on_the_next_step_without_a_double_hit() {
    let notes = tile_notes();
    for keyboard in [false, true] {
        let mut runner = playing_looper();
        let tile = tile_index(keyboard, &notes);
        internal_pulses(&mut runner, 12);
        internal_pulses(&mut runner, 6);

        assert_eq!(tap(&mut runner, keyboard, notes[0]), 1, "sounds live");

        assert_eq!(
            steps(&runner),
            json!([
                [{ "tile": tile, "kind": "press" }],
                [{ "tile": tile, "kind": "release" }],
            ]),
            "keyboard {keyboard}: press on the next step, release after it"
        );
        assert_eq!(
            note_ons(&internal_pulses(&mut runner, 6)),
            0,
            "keyboard {keyboard}: the next step skips what just sounded"
        );
        assert_eq!(
            note_ons(&internal_pulses(&mut runner, 12)),
            0,
            "keyboard {keyboard}"
        );
        assert_eq!(
            note_ons(&internal_pulses(&mut runner, 12)),
            1,
            "keyboard {keyboard}: the next pass plays it"
        );
    }
}

fn single_step(runner: &mut NativeRunner) {
    for input in [
        json!({ "type": "button_fn", "pressed": true }),
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        json!({ "type": "button_fn", "pressed": false }),
    ] {
        device_input(runner, input);
    }
}

#[test]
fn a_tap_while_stopped_lands_on_the_step_the_playhead_waits_on() {
    let notes = tile_notes();
    for keyboard in [false, true] {
        let mut runner = playing_looper();
        runner.send(HostMessage::TransportStop).unwrap();
        single_step(&mut runner);
        assert_eq!(looper_mode_and_step(&runner).1, 1);

        tap(&mut runner, keyboard, notes[0]);

        let tile = tile_index(keyboard, &notes);
        assert_eq!(
            steps(&runner),
            json!([
                [{ "tile": tile, "kind": "release" }],
                [{ "tile": tile, "kind": "press" }],
            ]),
            "keyboard {keyboard}: on step 2, not step 1"
        );
    }
}

#[test]
fn a_tap_at_play_lands_on_step_one_and_replays_one_loop_later() {
    let notes = tile_notes();
    for keyboard in [false, true] {
        let mut runner = playing_looper();
        let tile = tile_index(keyboard, &notes);

        assert_eq!(tap(&mut runner, keyboard, notes[0]), 1, "sounds live");

        assert_eq!(
            steps(&runner),
            json!([
                [{ "tile": tile, "kind": "press" }],
                [{ "tile": tile, "kind": "release" }],
            ]),
            "keyboard {keyboard}"
        );
        assert_eq!(
            note_ons(&internal_pulses(&mut runner, 12)),
            0,
            "keyboard {keyboard}: no double hit"
        );
        assert_eq!(
            note_ons(&internal_pulses(&mut runner, 12)),
            1,
            "keyboard {keyboard}: step 1 plays it at pulse 24"
        );
        assert_eq!(
            note_ons(&press_play(&mut runner)),
            1,
            "keyboard {keyboard}: step 1 sounds at Play"
        );
    }
}

#[test]
fn a_tap_late_in_step_one_lands_on_step_two_without_a_double_hit() {
    let notes = tile_notes();
    for keyboard in [false, true] {
        let mut runner = playing_looper();
        let tile = tile_index(keyboard, &notes);
        internal_pulses(&mut runner, 6);

        assert_eq!(tap(&mut runner, keyboard, notes[0]), 1, "sounds live");

        assert_eq!(
            steps(&runner),
            json!([
                [{ "tile": tile, "kind": "release" }],
                [{ "tile": tile, "kind": "press" }],
            ]),
            "keyboard {keyboard}"
        );
        assert_eq!(
            note_ons(&internal_pulses(&mut runner, 6))
                + note_ons(&internal_pulses(&mut runner, 12)),
            0,
            "keyboard {keyboard}: no double hit"
        );
        assert_eq!(
            note_ons(&internal_pulses(&mut runner, 12)),
            1,
            "keyboard {keyboard}: step 2 plays it at pulse 36"
        );
    }
}

/// A tap late in the loop's last step lands on step 0 and sounded live: a MIDI Start right after
/// it, which keeps playing from step 0, does not play it again there, but after Stop the next
/// Play's step 0 plays it as any recorded press.
#[test]
fn a_tap_ahead_of_step_0_sounds_once_through_a_start_and_again_after_stop() {
    let notes = tile_notes();
    for keyboard in [false, true] {
        for stopped in [false, true] {
            let label = format!("keyboard {keyboard}, stopped {stopped}");
            let mut runner = playing_looper();
            let tile = tile_index(keyboard, &notes);
            internal_pulses(&mut runner, 18);
            assert_eq!(
                tap(&mut runner, keyboard, notes[0]),
                1,
                "{label}: sounds live"
            );
            assert_eq!(
                steps(&runner)[0],
                json!([{ "tile": tile, "kind": "press" }])
            );
            let mut messages = if stopped {
                press_play(&mut runner)
            } else {
                let start = runner.send(HostMessage::MidiRealtimeStart).unwrap();
                assert_eq!(
                    runner.transport.current_ppqn_pulse, 0,
                    "{label}: Start rewinds"
                );
                start
            };
            assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
            messages.extend(internal_pulses(&mut runner, 6));
            assert_eq!(note_ons(&messages), usize::from(stopped), "{label}: step 0");
        }
    }
}
