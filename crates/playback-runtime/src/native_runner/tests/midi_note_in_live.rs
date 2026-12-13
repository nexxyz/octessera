//! A MIDI keyboard on channel n (1-8) plays layer Ln live: its Live Inst, its Arp and the Retrig
//! of the Delay Stamp on the tile its Looper records the key on while a key is down, at the key's
//! own note and velocity, transposed only with Notes In Transpose on; channels 9-16 play nothing.
//! Recording is in `midi_note_in_looper`.

use super::midi_note_in::{audio, keyboard_runner, midi, send_note, MIDI_SLOT};
use super::*;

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
fn a_key_plays_its_layers_live_inst_at_its_own_note_and_velocity() {
    let mut runner = keyboard_runner("life");
    runner.instruments[3].kind = InstrumentType::Synth;
    runner.instruments[3].note_behavior = NoteBehavior::Hold;
    runner.layers[0].link.live_slot = 3;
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

#[test]
fn channels_nine_to_sixteen_and_live_inst_none_play_nothing() {
    let mut runner = keyboard_runner("life");
    assert!(ons(&send_note(&mut runner, [0x98, 60, 90])).is_empty());
    runner.layers[0].link.live_slot = usize::MAX;
    assert!(ons(&send_note(&mut runner, [0x90, 60, 90])).is_empty());
}

#[test]
fn a_held_key_plays_its_layers_arp_until_its_key_up() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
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

/// A key ratchets by the Retrig of the stamp on the tile its layer's Looper records it on, the
/// tile its mapping plays the note on, never waiting for the stamp's Delay, through the rest of
/// the step until its key-up; a key off the scale, on no tile, repeats never.
#[test]
fn a_held_key_retriggers_by_the_stamp_of_its_notes_tile_until_its_key_up() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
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

    runner.layers[0].link.stamp_every_tile("0", 2);
    assert_eq!(runner.layers[0].engine.tile_for_note(61), None);
    let off_scale = ons(&send_note(&mut runner, [0x90, 61, 90]));
    let copies = ons(&step(&mut runner));
    assert_eq!(off_scale, [(0, 61, 90)]);
    assert!(copies.is_empty(), "{copies:?}");
}

/// A Drum key takes the stamp of the tile the Looper records it on, the lowest tile stamped with
/// its voice: Retrig 2 painted there ratchets the hit through the rest of the step, painted on the
/// voice's other tile it plays no copies.
#[test]
fn a_drum_key_retriggers_by_the_stamp_of_its_voices_lowest_tile() {
    for (x, y, copies) in [(6, 0, 2), (4, 2, 0)] {
        let mut runner = keyboard_runner("keys");
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.instruments[0].kind = InstrumentType::Drum;
        Arc::make_mut(&mut runner.instruments[0].drum_config)["assignments"] = json!([
            { "x": 4, "y": 2, "voice": 1 },
            { "x": 6, "y": 0, "voice": 1 },
        ]);
        let gm_note = drum_config::drum_voice_midi_note(&runner.instruments[0].drum_config, 1);
        runner.layers[0].link.set_stamp(1, "0", 2);
        runner.layers[0].link.paint_tile(x, y, 1);
        let hits = |messages: &[RunnerMessage]| {
            messages
                .iter()
                .map(|message| match message {
                    RunnerMessage::TileHits { hits } => hits.len(),
                    _ => 0,
                })
                .sum::<usize>()
        };
        step(&mut runner);
        let hit = hits(&send_note(&mut runner, [0x90, gm_note, 100]));
        let rest = hits(&step(&mut runner));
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
    runner.instruments[MIDI_SLOT].kind = InstrumentType::MidiDrum;
    runner.instruments[MIDI_SLOT].midi_drum.settings.enabled = true;
    runner.instruments[MIDI_SLOT].midi_drum.settings.channel = 10;
    runner.layers[0].link.live_slot = MIDI_SLOT;
    runner.layers[0].link.arp.mode = ArpMode::Up;
    let duration = u32::from(runner.instruments[MIDI_SLOT].midi_drum.settings.gate_ms);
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

/// The Arp strikes a Sampler key as it does a pad: its Octaves copies never move it off its
/// sample.
#[test]
fn the_arp_plays_a_sampler_key_on_its_own_sample_whatever_the_octaves() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.instruments[3].kind = InstrumentType::Sampler;
    runner.layers[0].link.live_slot = 3;
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.octave_spread = 1;
    let mut played = ons(&send_note(&mut runner, [0x90, 36, 90]));
    for _ in 0..3 {
        played.extend(ons(&step(&mut runner)));
    }
    assert!(!played.is_empty());
    assert!(
        played
            .iter()
            .all(|&(channel, note, _)| (channel, note) == (3, 36)),
        "{played:?}"
    );
}

/// A key held on Live Inst I1 while Live Inst moves to I2 ends on I1, and a drain and its
/// key-up after leave nothing held.
#[test]
fn a_live_inst_change_under_a_held_key_leaves_no_note_hanging() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[1].kind = InstrumentType::Synth;
    runner.layers[0].link.activate.slot = 1;
    runner.layers[0].link.deactivate.slot = 1;
    runner.rebuild_menu();
    send_note(&mut runner, [0x90, 61, 77]);
    runner.edit_menu_key("layers.0.link.liveInst", 1).unwrap();
    assert_eq!(runner.layers[0].link.live_slot, 1);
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
    runner.layers[1].link.live_slot = 1;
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
    runner.layers[1].link.live_slot = 0;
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
    step(&mut runner);
    runner.layers[0].link.root = "G#".into();
    runner.refresh_active_mapping_config();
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

/// Picking another MIDI In lets the old keyboard's keys up: their key-ups will never come.
#[test]
fn picking_another_midi_in_lets_the_held_keyboard_keys_up() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner
        .send(HostMessage::RuntimeResult {
            result: crate::RuntimeStoreResult::MidiListInputsResult {
                inputs: vec![crate::MidiPort {
                    id: "pads".into(),
                    name: "Pads".into(),
                }],
            },
        })
        .unwrap();
    send_note(&mut runner, [0x90, 60, 90]);
    assert_eq!(runner.keyboard_keys(), [(0, 60)]);

    assert!(runner.menu.focus_item_key("midi.input.pads"));
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );

    assert_eq!(
        audio(&messages),
        [MusicalEvent::NoteOff {
            channel: 0,
            note: 60
        }]
    );
    assert!(runner.keyboard_keys().is_empty());
}

/// Once MIDI In has sent Active Sensing, more than 300 ms without it means the device or cable is
/// gone, so its held keys go up; a device that never sends it is never timed out.
#[test]
fn a_device_that_stops_its_active_sensing_lets_its_keys_up() {
    use crate::tests::support::FakeHost;
    use std::time::{Duration, Instant};

    for senses in [false, true] {
        let mut runner = keyboard_runner("keys");
        runner.instruments[0].kind = InstrumentType::Synth;
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
        let start = Instant::now();
        let mut host = FakeHost {
            clock: Some(start),
            ..FakeHost::default()
        };
        let at = |runtime: &mut crate::PlaybackRuntime,
                  runner: &mut NativeRunner,
                  host: &mut FakeHost,
                  ms| {
            host.clock = Some(start + Duration::from_millis(ms));
            runtime.advance(1, runner, host).unwrap();
            runner.keyboard_keys()
        };
        runtime
            .dispatch_host_message(
                HostMessage::MidiNote {
                    channel: 0,
                    note: 60,
                    velocity: 90,
                },
                &mut runner,
                &mut host,
            )
            .unwrap();
        if senses {
            runtime
                .handle_midi_realtime_bytes_with_output(
                    &[0xFE],
                    Some(start),
                    &mut runner,
                    &mut host,
                )
                .unwrap();
        }

        assert_eq!(
            at(&mut runtime, &mut runner, &mut host, 300),
            [(0, 60)],
            "{senses}"
        );
        let after_silence = at(&mut runtime, &mut runner, &mut host, 301);
        assert_eq!(after_silence.is_empty(), senses, "{senses}");
    }
}

/// A held key with Active Sensing from the device, at `start`.
fn sensed_key(
    start: std::time::Instant,
) -> (
    NativeRunner,
    crate::PlaybackRuntime,
    crate::tests::support::FakeHost,
) {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = crate::tests::support::FakeHost {
        clock: Some(start),
        ..Default::default()
    };
    let key = HostMessage::MidiNote {
        channel: 0,
        note: 60,
        velocity: 90,
    };
    runtime
        .dispatch_host_message(key, &mut runner, &mut host)
        .unwrap();
    runtime
        .handle_midi_realtime_bytes_with_output(&[0xFE], Some(start), &mut runner, &mut host)
        .unwrap();
    (runner, runtime, host)
}

/// The keys a lost device leaves down go up even when Octessera itself sent All Notes Off just
/// before: that release is its own, not something MIDI In sent back.
#[test]
fn the_active_sensing_release_is_not_taken_for_an_echo() {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let (mut runner, mut runtime, mut host) = sensed_key(start);
    runtime.set_config(crate::RuntimeConfig {
        midi_echo_guard: true,
        ..runtime.config().clone()
    });

    host.clock = Some(start + Duration::from_millis(200));
    runtime.panic(&mut host).unwrap();
    host.clock = Some(start + Duration::from_millis(301));
    runtime.advance(1, &mut runner, &mut host).unwrap();

    assert!(runner.keyboard_keys().is_empty());
}

/// Another MIDI In, or none, starts without the old device's Active Sensing, so keys played on it
/// are not let up 300 ms later.
#[test]
fn picking_another_midi_in_forgets_the_old_ones_active_sensing() {
    use std::time::{Duration, Instant};
    let start = Instant::now();
    let (mut runner, mut runtime, mut host) = sensed_key(start);

    runtime
        .dispatch_runner_messages(
            vec![RunnerMessage::PlatformEffects {
                effects: vec![crate::RuntimePlatformEffect::MidiSelectInput {
                    id: Some("name:Other keys".into()),
                }],
            }],
            &mut runner,
            &mut host,
        )
        .unwrap();
    host.clock = Some(start + Duration::from_millis(301));
    runtime.advance(1, &mut runner, &mut host).unwrap();

    assert_eq!(runner.keyboard_keys(), [(0, 60)]);
}
