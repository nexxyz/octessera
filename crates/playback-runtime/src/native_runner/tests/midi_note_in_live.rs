//! A MIDI keyboard on channel n (1-8) presses layer Ln's tiles, each the one that plays the key's
//! note: they play the layer's Tile On instrument, its Arp and their stamp's Retrig while the key is
//! down, transposed only with Notes In Transpose on; channels 9-16 play nothing. Recording is in
//! `midi_note_in_looper`.

use super::midi_note_in::{audio, keyboard_runner, midi, send_note, MIDI_SLOT};
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumPad;

fn ons(messages: &[RunnerMessage]) -> Vec<(u8, u8, u8)> {
    audio(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn {
                channel,
                note,
                velocity,
                ..
            } => Some((channel, note, velocity)),
            _ => None,
        })
        .collect()
}

fn step(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    let pulses = runner.step_pulses_for_layer(0);
    pulse_by_pulse(runner, pulses)
}

#[test]
fn a_key_plays_its_layers_tile_on_inst_at_its_own_note_and_velocity() {
    let mut runner = keyboard_runner("life");
    runner.instruments[3].kind = InstrumentType::Synth;
    runner.instruments[3].note_behavior = NoteBehavior::Hold;
    runner.layers[0].link.activate.slot = 3;
    runner.refresh_all_layer_links();
    let played = ons(&send_note(&mut runner, [0x90, 61, 77]));
    assert_eq!(played, [(3, 61, 77)]);
    let up = audio(&send_note(&mut runner, [0x80, 61, 0]));
    assert!(
        up.iter().any(|event| matches!(
            event,
            MusicalEvent::NoteOff {
                channel: 3,
                note: 61
            }
        )),
        "{up:?}"
    );
}

/// A behavior that listens takes a key as it takes a finger: the key's column moves to its tile,
/// which sounds as hard as the key was struck, and the step after next is the sound's again.
#[test]
fn a_key_moves_a_listening_layers_column_to_its_tile() {
    for behavior in ["spectrum", "volumes", "waveform"] {
        for velocity in [30, 110] {
            let mut runner = keyboard_runner(behavior);
            runner.transport.transport = RuntimeTransportState::Playing;
            runner.wait_a_step_before_the_first();
            let played = ons(&send_note(&mut runner, [0x90, 60, velocity]));
            assert_eq!(played, [(0, 60, velocity)], "{behavior}");

            let (_, tile) = runner.tile_holders.keys_down(0).next().unwrap();
            let bottom = if behavior == "waveform" {
                tile
            } else {
                tile % GRID_WIDTH
            };
            let column: Vec<_> = (bottom..=tile).step_by(GRID_WIDTH).collect();
            let lit = |runner: &NativeRunner| -> Vec<usize> {
                let tiles = runner.layers[0].engine.model().unwrap().tiles;
                (0..tiles.len()).filter(|tile| tiles[*tile]).collect()
            };
            assert_eq!(lit(&runner), column, "{behavior}");
            step(&mut runner);
            assert_eq!(lit(&runner), column, "{behavior}, through the next step");
            step(&mut runner);
            assert!(lit(&runner).is_empty(), "{behavior}");
        }
    }
}

#[test]
fn channels_nine_to_sixteen_and_tile_on_with_no_inst_play_nothing() {
    let mut runner = keyboard_runner("life");
    assert!(ons(&send_note(&mut runner, [0x98, 60, 90])).is_empty());
    runner.layers[0].link.activate.slot = usize::MAX;
    runner.refresh_all_layer_links();
    assert!(ons(&send_note(&mut runner, [0x90, 60, 90])).is_empty());
}

#[test]
fn a_held_key_plays_its_layers_arp_until_its_key_up() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.octave_spread = 1;
    arp_turn_per_step(&mut runner, 0);
    let down = ons(&send_note(&mut runner, [0x90, 60, 90]));
    let octave = ons(&step(&mut runner));
    send_note(&mut runner, [0x80, 60, 0]);
    let after = ons(&step(&mut runner));
    assert_eq!(down, [(0, 60, 90)]);
    assert_eq!(octave, [(0, 72, 90)]);
    assert!(after.is_empty(), "{after:?}");
}

/// A key ratchets by the Retrig of the stamp on its tile, never waiting for the stamp's Delay,
/// through the rest of the step until its key-up.
#[test]
fn a_held_key_retriggers_by_the_stamp_of_its_notes_tile_until_its_key_up() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[0].link.set_stamp(1, "1/2", 2);
    let tile = runner.layers[0].engine.tile_for_note(62).unwrap();
    runner.layers[0]
        .link
        .paint_tile(tile % GRID_WIDTH, tile / GRID_WIDTH, 1);
    let at_once = ons(&send_note(&mut runner, [0x90, 62, 90]));
    let copy = ons(&step(&mut runner));
    send_note(&mut runner, [0x80, 62, 0]);
    let rest = ons(&step(&mut runner));
    assert_eq!(at_once, [(0, 62, 90)]);
    assert_eq!(
        copy,
        [(0, 62, 90), (0, 62, 90)],
        "both copies of a key held all step"
    );
    assert!(rest.is_empty(), "{rest:?}");
}

/// A Drum key takes the stamp of its tile, the lowest whose pad plays its voice: Retrig 2 painted
/// there ratchets the hit through the rest of the step, painted on the voice's other tile it plays
/// no copies.
#[test]
fn a_drum_key_retriggers_by_the_stamp_of_its_voices_lowest_tile() {
    for (x, y, copies) in [(6, 0, 2), (4, 2, 0)] {
        let mut runner = keyboard_runner("keys");
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.wait_a_step_before_the_first();
        runner.instruments[0].kind = InstrumentType::Drum;
        assign_drum_pads(
            &mut runner.instruments[0],
            json!([
                { "x": 4, "y": 2, "voice": 1 },
                { "x": 6, "y": 0, "voice": 1 },
            ]),
        );
        let gm_note = drum_config::drum_voice_midi_note(&runner.instruments[0].drum_config, 1);
        runner.layers[0].link.set_stamp(1, "0", 2);
        runner.layers[0].link.paint_tile(x, y, 1);
        step(&mut runner);
        let hit = pad_events(&send_note(&mut runner, [0x90, gm_note, 100])).len();
        let rest = pad_events(&step(&mut runner)).len();
        assert_eq!((hit, rest), (1, copies), "stamp on ({x}, {y})");
    }
}

#[test]
fn notes_in_transpose_moves_a_key_by_its_layers_play_transpose() {
    for (transpose, expected) in [(false, 60), (true, 62)] {
        let mut runner = keyboard_runner("life");
        runner.transpose.offsets[0] = 2;
        runner.transpose.enabled[0] = true;
        runner.midi.notes_in_transpose = transpose;
        let played = ons(&send_note(&mut runner, [0x90, 60, 90]));
        assert_eq!(played, [(0, expected, 90)], "transpose {transpose}");
        let up = audio(&send_note(&mut runner, [0x80, 60, 0]));
        assert!(
            up.iter().any(
                |event| matches!(event, MusicalEvent::NoteOff { note, .. } if *note == expected)
            ),
            "transpose {transpose}: {up:?}"
        );
    }
}

/// An Arp turn on a MIDI Drum plays the slot's Duration, as a Link hit does, so the key-up has
/// nothing left to end.
#[test]
fn a_key_on_a_midi_drum_with_the_arp_on_strikes_for_its_duration() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.instruments[MIDI_SLOT].kind = InstrumentType::MidiDrum;
    runner.instruments[MIDI_SLOT].midi_drum.settings.enabled = true;
    runner.instruments[MIDI_SLOT].midi_drum.settings.channel = 10;
    runner.instruments[MIDI_SLOT].midi_drum.assignments = vec![NativeMidiDrumPad {
        pad: Pad::of_tile(2, 3),
        note: 38,
        velocity: 100,
    }];
    runner.layers[0].link.activate.slot = MIDI_SLOT;
    runner.refresh_all_layer_links();
    runner.layers[0].link.arp.mode = ArpMode::Up;
    let duration = u32::from(runner.instruments[MIDI_SLOT].midi_drum.settings.gate.ms);
    let down = midi(&send_note(&mut runner, [0x90, 38, 90]));
    let up = midi(&send_note(&mut runner, [0x80, 38, 0]));
    assert!(
        matches!(
            down[..],
            [MusicalEvent::NoteOn {
                channel: 9,
                note: 38,
                duration_ms: Some(ms),
                ..
            }] if ms == duration
        ),
        "{down:?}"
    );
    assert!(up.is_empty(), "{up:?}");
}

/// The Arp's Octaves copies never move a Sampler key off its sample.
#[test]
fn the_arp_plays_a_sampler_key_on_its_own_sample_whatever_the_octaves() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.instruments[3].kind = InstrumentType::Sampler;
    runner.layers[0].link.activate.slot = 3;
    runner.refresh_all_layer_links();
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.octave_spread = 1;
    runner.handle_sample_assignment_grid_press(3, 0, 2, 2);
    let mut played = pad_hits(&send_note(&mut runner, [0x90, 36, 90]));
    for _ in 0..3 {
        played.extend(pad_hits(&step(&mut runner)));
    }
    assert!(played.len() > 1, "{played:?}");
    assert!(
        played
            .iter()
            .all(|hit| (hit.voice, hit.pad, hit.pitch_cents) == (0, 18, 0)),
        "{played:?}"
    );
}

/// A key whose pad is cleared under it falls silent in the Arp, as an empty pad does, and leaves
/// nothing held at its key-up, whatever the Sampler's Note Mode.
#[test]
fn a_key_whose_pad_is_cleared_falls_silent_in_the_arp() {
    for note_behavior in [NoteBehavior::Hold, NoteBehavior::Oneshot] {
        let mut runner = keyboard_runner("keys");
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.wait_a_step_before_the_first();
        runner.instruments[3].kind = InstrumentType::Sampler;
        runner.instruments[3].note_behavior = note_behavior;
        runner.layers[0].link.activate.slot = 3;
        runner.refresh_all_layer_links();
        runner.layers[0].link.arp.mode = ArpMode::Up;
        runner.handle_sample_assignment_grid_press(3, 0, 2, 2);
        send_note(&mut runner, [0x90, 36, 90]);
        assert!(!pad_hits(&internal_pulses(&mut runner, 24)).is_empty());
        runner.handle_sample_assignment_grid_press(3, 0, 2, 2);
        assert!(runner.instruments[3].sample_assignments.is_empty());
        let after = internal_pulses(&mut runner, 24);
        assert!(ons(&after).is_empty() && pad_hits(&after).is_empty());
        send_note(&mut runner, [0x80, 36, 0]);
        internal_pulses(&mut runner, 48);
        assert_eq!(runner.held_keys.held_count(), 0, "{note_behavior:?}");
    }
}

/// A key held on Tile On's I1 while Tile On moves to I2 ends on I1, and a drain and its
/// key-up after leave nothing held.
#[test]
fn a_tile_on_inst_change_under_a_held_key_leaves_no_note_hanging() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[1].kind = InstrumentType::Synth;
    runner.rebuild_menu();
    send_note(&mut runner, [0x90, 61, 77]);
    runner
        .edit_menu_key("layers.0.link.mapping.activate.slot", 1)
        .unwrap();
    assert_eq!(runner.layers[0].link.activate.slot, 1);
    let mut ended = audio(&runner.messages_without_snapshot().unwrap());
    runner.toggle_layer_trigger_gate(0);
    ended.extend(audio(&runner.messages_without_snapshot().unwrap()));
    ended.extend(audio(&send_note(&mut runner, [0x80, 61, 0])));
    assert_eq!(
        ended,
        [MusicalEvent::NoteOff {
            channel: 0,
            note: 61
        }]
    );
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// A keyboard's All Sound Off, All Notes Off or channel mode change (Omni/Mono/Poly, which end all
/// notes too) on channel 1 lets up every key still down there, and only there.
#[test]
fn all_sound_or_notes_off_lets_up_the_keyboard_keys_on_its_channel() {
    for controller in [120, 123, 124, 125, 126, 127] {
        all_off_lets_up_the_keyboard_keys_on_its_channel(controller);
    }
}

fn all_off_lets_up_the_keyboard_keys_on_its_channel(controller: u8) {
    let mut runner = keyboard_runner("keys");
    runner.layers[1].link.activate.slot = 1;
    runner.refresh_all_layer_links();
    runner.instruments[1].kind = InstrumentType::Synth;
    runner.instruments[1].note_behavior = NoteBehavior::Hold;
    for bytes in [[0x90, 60, 90], [0x90, 64, 90], [0x91, 67, 90]] {
        send_note(&mut runner, bytes);
    }
    let messages = runner
        .send(
            crate::MidiControlChange {
                channel: 0,
                controller,
                value: 0,
                detail: 0,
            }
            .into(),
        )
        .unwrap();
    let mut ended = audio(&messages);
    ended.sort_by_key(|event| format!("{event:?}"));
    assert_eq!(
        ended,
        [
            MusicalEvent::NoteOff {
                channel: 0,
                note: 60
            },
            MusicalEvent::NoteOff {
                channel: 0,
                note: 64
            }
        ]
    );
    assert_eq!(runner.keyboard_keys(), [(1, 67)]);
}

/// L1 and L2 both play I1 live. A drain of L1, as its Arp turning on and off, releases L2's key
/// on I1 too, and forgets it there: its later key-up leaves alone the note L1 struck on that pitch
/// since.
#[test]
fn a_drain_forgets_every_key_it_releases_whichever_layer_holds_it() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.layers[1].link.activate.slot = 0;
    runner.refresh_all_layer_links();
    runner.layers[1].link.stamp_every_tile("0", 2);
    send_note(&mut runner, [0x91, 62, 77]);
    assert!(!runner.delayed_link_events[1].is_empty());
    let arp = "layers.0.link.arp.mode";
    runner.menu.set_enum_value_for_key(arp, "up");
    runner.apply_or_schedule_menu_key(arp).unwrap();
    assert!(
        runner.delayed_link_events[1].is_empty(),
        "the forgotten key's Retrig copies go with it"
    );
    let drained = audio(&runner.messages_without_snapshot().unwrap());
    assert_eq!(
        drained,
        [MusicalEvent::NoteOff {
            channel: 0,
            note: 62
        }]
    );
    runner.menu.set_enum_value_for_key(arp, "none");
    runner.apply_or_schedule_menu_key(arp).unwrap();
    assert_eq!(ons(&send_note(&mut runner, [0x90, 62, 77])), [(0, 62, 77)]);
    let up = audio(&send_note(&mut runner, [0x81, 62, 0]));
    assert!(up.is_empty(), "{up:?}");
    assert_eq!(runner.held_keys.held_count(), 1);
}

/// A Root change waits for the layer's next step to drain it; a key pressed before that step
/// takes the drain at its press, so the step leaves the key down until its key-up.
#[test]
fn a_key_pressed_after_a_root_change_takes_the_drain_and_holds_through_the_step() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    step(&mut runner);
    runner.layers[0].link.root = "G#".into();
    runner.refresh_all_layer_links();
    assert_eq!(ons(&send_note(&mut runner, [0x90, 62, 77])), [(0, 62, 77)]);
    let stepped = audio(&step(&mut runner));
    assert!(stepped.is_empty(), "{stepped:?}");
    assert_eq!(
        audio(&send_note(&mut runner, [0x80, 62, 0])),
        [MusicalEvent::NoteOff {
            channel: 0,
            note: 62
        }]
    );
    assert_eq!(runner.held_keys.held_count(), 0);
}
