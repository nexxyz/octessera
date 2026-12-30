//! A live press at intensity 0 on a tile whose step's note sounds: it ends the note as a note-off
//! does, through the layer's Arp too. And a press while Tile On plays no note, which is silent and
//! leaves the tile's event to the step.

use super::arp_fixtures::arp_pool_keys;
use super::midi_note_in::{playing_looper, send_note, tile_notes};
use super::*;

const STEP: u32 = 12;

fn pad(runner: &mut NativeRunner, down: bool) -> Vec<String> {
    let kind = if down { "grid_press" } else { "grid_release" };
    let messages = device_input(runner, json!({ "type": kind, "x": 0, "y": 0 }));
    words(&messages, false)
}

/// A two-step Looper on a Hold instrument, replaying tile 0's note, whose Off is still to come.
fn replaying_looper(arp: ArpMode) -> NativeRunner {
    let mut runner = playing_looper();
    runner.layers[0].link.arp.mode = arp;
    pad(&mut runner, true);
    internal_pulses(&mut runner, STEP);
    pad(&mut runner, false);
    internal_pulses(&mut runner, STEP);
    match arp {
        ArpMode::None => assert_eq!(runner.held_keys.held(0).len(), 1),
        _ => assert_eq!(arp_pool_keys(&runner, 0).len(), 1),
    }
    runner
}

fn set_offset(runner: &mut NativeRunner, offset: i32) {
    runner.layers[0].link.intensity.offset = offset;
    runner.refresh_all_layer_links();
}

/// Taps tile 0 at intensity 0.
fn tap_silently(runner: &mut NativeRunner) {
    set_offset(runner, -127);
    pad(runner, true);
    pad(runner, false);
}

#[test]
fn a_silent_press_takes_its_tiles_key_out_of_the_arp() {
    let mut runner = replaying_looper(ArpMode::Up);
    tap_silently(&mut runner);
    assert!(arp_pool_keys(&runner, 0).is_empty());
    internal_pulses(&mut runner, 4 * STEP);
    assert!(arp_pool_keys(&runner, 0).is_empty());
    assert!(runner.held_keys.held(0).is_empty());
}

#[test]
fn a_silent_press_drops_its_tiles_waiting_retrig_copies() {
    let mut runner = playing_looper();
    runner.layers[0].link.stamp_every_tile("0", 3);
    pad(&mut runner, true);
    internal_pulses(&mut runner, STEP);
    pad(&mut runner, false);
    internal_pulses(&mut runner, STEP);
    assert!(!runner.delayed_link_events[0].is_empty(), "copies wait");
    tap_silently(&mut runner);
    assert!(runner.held_keys.held(0).is_empty());
    let presses = |runner: &NativeRunner| {
        runner.delayed_link_events[0]
            .iter()
            .any(|entry| entry.events.iter().any(|event| event.press().is_some()))
    };
    assert!(!presses(&runner), "no copy strikes the tile again");
}

/// Stop ends every step's note, so a tap at intensity 0 afterwards leaves a key held on
/// another layer at the tile's pitch down.
#[test]
fn a_silent_press_after_stop_ends_no_held_key_of_its_pitch() {
    let mut runner = replaying_looper(ArpMode::None);
    let note = tile_notes()[0];
    runner.send(HostMessage::TransportStop).unwrap();
    assert!(runner.held_keys.held(0).is_empty());
    hold_foreign_key(&mut runner, 0, note);
    set_offset(&mut runner, -127);
    let tapped = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    assert!(words(&tapped, false).is_empty(), "{tapped:?}");
    assert_eq!(runner.held_keys.held(0).len(), 1);
}

/// Holds a keyboard key at `note` on layer 2, which plays `slot`.
fn hold_foreign_key(runner: &mut NativeRunner, slot: u8, note: u8) {
    runner
        .replace_layer_engine_with_config(1, NativeBehavior::Keys, Value::Null, None)
        .unwrap();
    runner.layers[1].link.activate.slot = usize::from(slot);
    runner.refresh_all_layer_links();
    send_note(runner, [0x91, note, 100]);
    assert_eq!(runner.held_keys.held(slot), [note]);
}

/// Once a silent tap ended the loop's note, neither another tap nor the loop's Off ends a key
/// held since at its pitch.
#[test]
fn a_silent_press_leaves_another_key_of_its_pitch_held() {
    let note = tile_notes()[0];
    for tap_again in [true, false] {
        let mut runner = replaying_looper(ArpMode::None);
        tap_silently(&mut runner);
        assert!(runner.held_keys.held(0).is_empty());
        hold_foreign_key(&mut runner, 0, note);
        if tap_again {
            tap_silently(&mut runner);
        }
        internal_pulses(&mut runner, STEP);
        assert_eq!(runner.held_keys.held(0), [note], "tap again {tap_again}");
    }
}

/// A Sequencer with no scan whose Tile Off strikes a Hold Synth and whose Tile On ends the note:
/// the tap that lights the tile again ends it at the step, whatever Note Preview says.
#[test]
fn a_tile_lit_again_ends_the_note_its_tile_off_struck() {
    for note_preview in [true, false] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "sequencer".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        let link = &mut runner.layers[0].link;
        link.scan_mode = ScanMode::None;
        link.note_preview = note_preview;
        for (event, action) in [
            (&mut link.activate, TriggerAction::NoteOff),
            (&mut link.stable, TriggerAction::None),
            (&mut link.deactivate, TriggerAction::NoteOn),
        ] {
            (event.slot, event.action) = (0, action);
        }
        runner.refresh_all_layer_links();
        super::midi_note_in::press_play(&mut runner);
        internal_pulses(&mut runner, STEP);
        for (tap, held) in [(1, 0), (2, 1), (3, 0), (4, 1)] {
            let messages = [true, false].map(|down| pad(&mut runner, down));
            assert!(messages.concat().is_empty(), "tap {tap}: {messages:?}");
            for _ in 0..3 {
                internal_pulses(&mut runner, STEP);
            }
            assert_eq!(
                runner.held_keys.held(0).len(),
                held,
                "Note Preview {note_preview}, after tap {tap}"
            );
        }
    }
}
