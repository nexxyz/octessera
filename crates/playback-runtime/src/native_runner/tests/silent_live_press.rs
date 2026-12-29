//! A live press at intensity 0 on a tile whose step's note sounds: it ends the note as a note-off
//! does, on the Live Inst and through the layer's Arp, and leaves the step's own note-off to come.

use super::arp_fixtures::arp_pool_keys;
use super::midi_note_in::{playing_looper, send_note, tile_notes, MIDI_SLOT};
use super::*;

const STEP: u32 = 12;

fn pad(runner: &mut NativeRunner, down: bool) -> Vec<String> {
    let kind = if down { "grid_press" } else { "grid_release" };
    let messages = device_input(runner, json!({ "type": kind, "x": 0, "y": 0 }));
    words(&messages, false)
}

/// A two-step Looper on a Hold instrument, replaying tile 0's note, whose Off is still to come.
fn replaying_looper(live_slot: usize, arp: ArpMode) -> NativeRunner {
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
    runner.layers[0].link.live_slot = live_slot;
    runner.refresh_all_layer_links();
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
    let mut runner = replaying_looper(0, ArpMode::Up);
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

/// With Live Inst on another instrument the press ends nothing there, and the loop's own Off
/// still ends the note its step played.
#[test]
fn a_silent_press_on_another_live_inst_leaves_the_steps_off_to_come() {
    let mut runner = replaying_looper(MIDI_SLOT, ArpMode::None);
    tap_silently(&mut runner);
    internal_pulses(&mut runner, 4 * STEP);
    assert!(runner.held_keys.held(0).is_empty(), "the note is stuck");
}

/// Stop ends every step's note, so a tap at intensity 0 afterwards leaves a key held on
/// another layer at the tile's pitch down.
#[test]
fn a_silent_press_after_stop_ends_no_held_key_of_its_pitch() {
    let mut runner = replaying_looper(0, ArpMode::None);
    let note = tile_notes()[0];
    runner.send(HostMessage::TransportStop).unwrap();
    assert!(runner.held_keys.held(0).is_empty());
    hold_foreign_key(&mut runner, 0, note);
    set_offset(&mut runner, -127);
    let tapped = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    assert!(words(&tapped, false).is_empty(), "{tapped:?}");
    assert_eq!(runner.held_keys.held(0).len(), 1);
}

/// Holds a keyboard key at `note` on layer 2, whose Live Inst is `slot`.
fn hold_foreign_key(runner: &mut NativeRunner, slot: u8, note: u8) {
    runner
        .replace_layer_engine_with_config(1, NativeBehavior::Keys, Value::Null, None)
        .unwrap();
    runner.layers[1].link.live_slot = usize::from(slot);
    runner.refresh_all_layer_links();
    send_note(runner, [0x91, note, 100]);
    assert_eq!(runner.held_keys.held(slot), [note]);
}

/// Once a silent tap ended the loop's note, neither another tap nor the loop's Off ends a key
/// held since at its pitch; nor does a tap whose Live Inst plays none of the tile's notes.
#[test]
fn a_silent_press_leaves_another_key_of_its_pitch_held() {
    let note = tile_notes()[0];
    for tap_again in [true, false] {
        let mut runner = replaying_looper(0, ArpMode::None);
        tap_silently(&mut runner);
        assert!(runner.held_keys.held(0).is_empty());
        hold_foreign_key(&mut runner, 0, note);
        if tap_again {
            tap_silently(&mut runner);
        }
        internal_pulses(&mut runner, STEP);
        assert_eq!(runner.held_keys.held(0), [note], "tap again {tap_again}");
    }
    let mut runner = replaying_looper(3, ArpMode::None);
    runner.instruments[3] = runner.instruments[0].clone();
    hold_foreign_key(&mut runner, 3, note);
    tap_silently(&mut runner);
    assert_eq!(runner.held_keys.held(3), [note], "another Live Inst");
}
