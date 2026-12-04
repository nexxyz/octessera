//! A keyboard key held down on an overdubbing Looper keeps its tile lit and its note sounding
//! until its key-up, as a held pad does, through Clear Loop and a Length shrink; Stop ends it.

use super::super::midi_note_in::{audio, playing_looper, send_note, tile_notes, MIDI_SLOT};
use super::*;

fn menu_action(runner: &mut NativeRunner, label: &str) -> Vec<RunnerMessage> {
    runner.menu.open_labels(&["Build", "L1: looper"]);
    runner.menu.select_label(label);
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }))
}

fn shrink_length(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let mut messages = menu_action(runner, "Length");
    messages.extend(device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": -1, "id": "main" }),
    ));
    messages.extend(menu_action(runner, "Length"));
    messages
}

fn tile_lit(runner: &NativeRunner) -> bool {
    runner.active_engine().model().unwrap().tiles[0]
}

/// Recorded at step 1 of 2, the key's tile lights at the next step without striking it again,
/// and stays lit and sounding through each of Clear Loop, a shrink to Length 1, which leaves its
/// press outside, until the key-up ends both.
#[test]
fn a_held_keyboard_key_stays_lit_and_sounding_until_its_key_up() {
    let note = tile_notes()[0];
    let off = format!("-{note}");
    for action in ["Clear Loop", "Length"] {
        let mut runner = playing_looper();
        internal_pulses(&mut runner, 12);
        assert_eq!(
            words(&send_note(&mut runner, [0x90, note, 100]), false),
            [format!("+{note}")]
        );
        let mut played = words(&internal_pulses(&mut runner, 12), false);
        assert!(tile_lit(&runner), "{action}: lit once recorded");
        played.extend(words(
            &match action {
                "Clear Loop" => menu_action(&mut runner, action),
                _ => shrink_length(&mut runner),
            },
            false,
        ));
        if action == "Length" {
            assert_eq!(runner.active_layer().behavior_config["lengthSteps"], 1);
        }
        played.extend(words(&internal_pulses(&mut runner, 24), false));
        assert!(played.is_empty(), "{action}: {played:?}");
        assert!(tile_lit(&runner), "{action}: lit while the key is down");
        let up = words(&send_note(&mut runner, [0x80, note, 0]), false);
        assert_eq!(up, std::slice::from_ref(&off), "{action}");
        assert!(!tile_lit(&runner), "{action}: dark at the key-up");
        let after = words(&internal_pulses(&mut runner, 12), false);
        assert!(after.is_empty(), "{action}: {after:?}");
    }
}

/// Stop ends the note of a key still down, whose key-up then ends nothing.
#[test]
fn stop_ends_a_held_keyboard_key_whose_key_up_ends_nothing() {
    let note = tile_notes()[0];
    let mut runner = playing_looper();
    internal_pulses(&mut runner, 12);
    send_note(&mut runner, [0x90, note, 100]);
    internal_pulses(&mut runner, 12);
    let stopped = words(&runner.send(HostMessage::TransportStop).unwrap(), false);
    assert_eq!(stopped, [format!("-{note}")]);
    assert!(words(&send_note(&mut runner, [0x80, note, 0]), false).is_empty());
    assert!(words(&internal_pulses(&mut runner, 12), false).is_empty());
}

/// A key pressed in the step Clear Loop darkened a replayed tile in sounds once, where it was
/// played, and ends at its key-up, instead of the step striking its tile again.
#[test]
fn a_keyboard_key_pressed_after_clear_loop_in_its_step_sounds_once() {
    let notes = tile_notes();
    let (note, looped) = (notes[0], notes[GRID_WIDTH]);
    assert_ne!(note, looped);
    let mut runner = playing_looper();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 1 }));
    internal_pulses(&mut runner, 12);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 1 }),
    );
    let replayed = words(&internal_pulses(&mut runner, 12), false);
    assert!(replayed.contains(&format!("+{looped}")), "{replayed:?}");
    let mut played = words(&menu_action(&mut runner, "Clear Loop"), false);
    assert_eq!(
        words(&send_note(&mut runner, [0x90, note, 100]), false),
        [format!("+{note}")]
    );
    played.extend(words(&internal_pulses(&mut runner, 12), false));
    assert_eq!(played, [format!("-{looped}")]);
    assert!(tile_lit(&runner), "lit while the key is down");
    let up = words(&send_note(&mut runner, [0x80, note, 0]), false);
    assert_eq!(up, [format!("-{note}")]);
    assert!(!tile_lit(&runner), "dark at the key-up");
    let after = words(&internal_pulses(&mut runner, 24), false);
    assert_eq!(after, [format!("+{note}"), format!("-{note}")]);
}

/// Punching out with the key still down records its release then, as for a held pad, and the
/// key's tile stays lit and its note sounding until the key-up, which records nothing more.
#[test]
fn punching_out_keeps_a_held_keyboard_key_lit_and_sounding_until_its_key_up() {
    let note = tile_notes()[0];
    let mut runner = playing_looper();
    internal_pulses(&mut runner, 12);
    send_note(&mut runner, [0x90, note, 100]);
    internal_pulses(&mut runner, 12);
    let mut played = words(&menu_action(&mut runner, "Punch In/Out"), false);
    assert_eq!(looper_mode_and_step(&runner).0, "play");
    let steps = json!([
        [{ "tile": 0, "kind": "release" }],
        [{ "tile": 0, "kind": "press" }],
    ]);
    assert_eq!(
        runner.active_engine().serialized_state().unwrap()["steps"],
        steps
    );
    played.extend(words(&internal_pulses(&mut runner, 24), false));
    assert!(played.is_empty(), "{played:?}");
    assert!(tile_lit(&runner), "lit while the key is down");
    let up = words(&send_note(&mut runner, [0x80, note, 0]), false);
    assert_eq!(up, [format!("-{note}")]);
    assert!(!tile_lit(&runner), "dark at the key-up");
    assert_eq!(
        runner.active_engine().serialized_state().unwrap()["steps"],
        steps
    );
}

/// A Looper with a half-step Delay on its Off row and Live Inst on `live_slot`, its tile 0 lit by
/// the replay, then cleared by Clear Loop in the same step.
fn looper_cleared_on_a_replayed_tile(live_slot: usize) -> NativeRunner {
    let mut runner = playing_looper();
    runner.layers[0].link.live_slot = live_slot;
    runner.layers[0].link.deactivate.timing.delay = super::super::step_landing::link_delay("1/2");
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    internal_pulses(&mut runner, 12);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 0 }),
    );
    let note = tile_notes()[0];
    assert!(words(&internal_pulses(&mut runner, 12), false).contains(&format!("+{note}")));
    assert!(words(&menu_action(&mut runner, "Clear Loop"), false).is_empty());
    runner
}

/// Presses (`down`) or lets up tile 0 with a pad or with its keyboard key.
fn press_tile_zero(runner: &mut NativeRunner, pad: bool, down: bool) -> Vec<RunnerMessage> {
    let note = tile_notes()[0];
    let kind = if down { "grid_press" } else { "grid_release" };
    match pad {
        true => device_input(runner, json!({ "type": kind, "x": 0, "y": 0 })),
        false => send_note(runner, [if down { 0x90 } else { 0x80 }, note, 100]),
    }
}

/// With Live Inst on another instrument than the Link, a pad or keyboard key pressed on the tile
/// ends the replayed Link note at once, despite the Off row's Delay, and sounds once on Live Inst
/// until its release, instead of leaving the Link note held.
#[test]
fn a_key_on_a_tile_clear_loop_darkened_ends_its_replayed_link_note() {
    let note = tile_notes()[0];
    for pad in [false, true] {
        let mut runner = looper_cleared_on_a_replayed_tile(MIDI_SLOT);
        let down = press_tile_zero(&mut runner, pad, true);
        assert_eq!(words(&down, false), [format!("-{note}")], "pad {pad}");
        assert_eq!(words(&down, true), [format!("+{note}")], "pad {pad}");
        let step = internal_pulses(&mut runner, 12);
        assert!(words(&step, false).is_empty() && words(&step, true).is_empty());
        let up = press_tile_zero(&mut runner, pad, false);
        assert!(words(&up, false).is_empty(), "pad {pad}");
        assert_eq!(words(&up, true), [format!("-{note}")], "pad {pad}");
    }
}

/// With Live Inst on the Link's instrument, the key's own strike takes over the replayed note:
/// no Off, delayed or not, cuts the key before its key-up.
#[test]
fn a_key_on_its_link_instrument_after_clear_loop_sounds_until_its_key_up() {
    let note = tile_notes()[0];
    let mut runner = looper_cleared_on_a_replayed_tile(0);
    let down = words(&send_note(&mut runner, [0x90, note, 100]), false);
    assert_eq!(down.last(), Some(&format!("+{note}")), "{down:?}");
    let step = words(&internal_pulses(&mut runner, 12), false);
    assert!(step.is_empty(), "{step:?}");
    let up = words(&send_note(&mut runner, [0x80, note, 0]), false);
    assert_eq!(up, [format!("-{note}")]);
}

/// With the Arp on over two octaves and Live Inst on the Link's instrument, the key on the
/// cleared tile leaves nothing sounding once it is let up.
#[test]
fn an_arpeggiated_key_after_clear_loop_leaves_nothing_held() {
    let note = tile_notes()[0];
    let mut runner = playing_looper();
    let arp = &mut runner.layers[0].link.arp;
    arp.mode = crate::native_runner::ArpMode::Up;
    arp.speed = crate::native_runner::ArpSpeed::from_wire_name("1/32").unwrap();
    arp.octave_spread = 2;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    internal_pulses(&mut runner, 12);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 0 }),
    );
    internal_pulses(&mut runner, 9);
    menu_action(&mut runner, "Clear Loop");
    let mut played = words(&send_note(&mut runner, [0x90, note, 100]), false);
    played.extend(words(&internal_pulses(&mut runner, 15), false));
    played.extend(words(&send_note(&mut runner, [0x80, note, 0]), false));
    assert!(runner.held_keys.held(0).is_empty(), "{played:?}");
    let pool = super::super::arp_fixtures::arp_pool_keys(&runner, 0);
    assert!(pool.is_empty(), "{pool:?} {played:?}");
}

fn tile_hits(messages: &[RunnerMessage]) -> Vec<(u8, u8)> {
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::TileHits { hits } => hits.clone(),
            _ => Vec::new(),
        })
        .map(|hit| (hit.tile, hit.velocity))
        .collect()
}

/// With Live Inst on the Link's Hold Sampler, the keyboard key for a replayed pad that Clear
/// Loop darkened ends the pad's sample at once and sounds its own note until its key-up,
/// instead of leaving the pad's sample sounding until Stop.
#[test]
fn a_sampler_key_after_clear_loop_ends_the_replayed_pad() {
    let mut runner = playing_looper();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.instruments[0].sample_assignments = vec![NativeSampleAssignment {
        x: 0,
        y: 0,
        sample_slot: 0,
        level: None,
        tune_semis: 0,
        tune_cents: 0,
    }];
    runner.layers[0].link.live_slot = 0;
    runner.layers[0].link.deactivate.timing.delay = super::super::step_landing::link_delay("1/2");
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    internal_pulses(&mut runner, 12);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 0 }),
    );
    let replayed = tile_hits(&internal_pulses(&mut runner, 12));
    assert!(replayed
        .iter()
        .any(|&(tile, velocity)| tile == 0 && velocity > 0));
    assert!(tile_hits(&menu_action(&mut runner, "Clear Loop")).is_empty());
    let down = send_note(&mut runner, [0x90, 36, 100]);
    assert_eq!(tile_hits(&down), [(0, 0)], "{down:?}");
    let on = MusicalEvent::NoteOn {
        channel: 0,
        note: 36,
        velocity: 100,
        duration_ms: None,
    };
    assert_eq!(audio(&down), [on]);
    let up = send_note(&mut runner, [0x80, 36, 0]);
    assert_eq!(
        audio(&up),
        [MusicalEvent::NoteOff {
            channel: 0,
            note: 36
        }]
    );
}
