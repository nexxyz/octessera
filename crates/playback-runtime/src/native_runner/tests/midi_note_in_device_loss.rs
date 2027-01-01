//! A MIDI keyboard that goes away lets its held keys up: picking another MIDI In, or Active
//! Sensing stopping after the device has sent it.

use super::midi_note_in::{audio, keyboard_runner, send_note};
use super::*;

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
/// gone, so its held keys go up and its wheels rest; a device that never sends it is never timed out.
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
        let bend = crate::MidiControlChange::parse(&[0xE0, 127, 127]).unwrap();
        runtime
            .dispatch_host_message(bend.into(), &mut runner, &mut host)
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
        let rests = runner.layers[0].wheels == Default::default();
        assert_eq!(rests, senses, "{senses}");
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

/// Any message says the device is there: one that leaves Active Sensing out while it sends something
/// else keeps its keys, until it has sent nothing for more than 300 ms.
#[test]
fn whatever_the_device_sends_shows_it_is_there() {
    use std::time::{Duration, Instant};
    for bytes in [
        &[0xD0, 90][..],
        &[0xE0, 0, 90],
        &[0xB0, 74, 20],
        &[0x90, 64, 90],
        &[0xA0, 60, 90],
        &[0xF8],
    ] {
        let start = Instant::now();
        let (mut runner, mut runtime, mut host) = sensed_key(start);
        let at = |ms| start + Duration::from_millis(ms);
        host.clock = Some(at(200));
        let message = crate::MidiControlChange::parse(bytes)
            .map(HostMessage::from)
            .or_else(|| crate::MidiNote::parse(bytes).map(HostMessage::from));
        match message {
            Some(message) => {
                runtime
                    .dispatch_host_message(message, &mut runner, &mut host)
                    .unwrap();
            }
            None => {
                runtime
                    .handle_midi_realtime_bytes_with_output(
                        bytes,
                        Some(at(200)),
                        &mut runner,
                        &mut host,
                    )
                    .unwrap();
            }
        }
        for (ms, held) in [(500, true), (501, false)] {
            host.clock = Some(at(ms));
            runtime.advance(1, &mut runner, &mut host).unwrap();
            let down = runner.keyboard_keys().contains(&(0, 60));
            assert_eq!(down, held, "{bytes:02X?} at {ms} ms");
        }
    }
}

/// What Octessera itself sent and hears back says nothing about the device.
#[test]
fn an_echo_does_not_show_the_device_is_there() {
    use std::time::{Duration, Instant};
    for control in [true, false] {
        let start = Instant::now();
        let (mut runner, mut runtime, mut host) = sensed_key(start);
        runtime.set_config(crate::RuntimeConfig {
            midi_out_enabled: true,
            midi_echo_guard: true,
            ..runtime.config().clone()
        });
        host.clock = Some(start + Duration::from_millis(200));
        if !control {
            let play = HostMessage::DeviceInput {
                input: json!({ "type": "button_s", "pressed": true }),
                request_snapshot: None,
            };
            runtime
                .dispatch_host_message(play, &mut runner, &mut host)
                .unwrap();
            assert!(host.midi_messages.contains(&vec![0xFA]));
        }
        if control {
            runtime.panic(&mut host).unwrap();
            let all_notes_off = crate::MidiControlChange::parse(&[0xB0, 123, 0]).unwrap();
            runtime
                .dispatch_host_message(all_notes_off.into(), &mut runner, &mut host)
                .unwrap();
        } else {
            runtime
                .handle_midi_realtime_bytes_with_output(&[0xFA], None, &mut runner, &mut host)
                .unwrap();
        }
        assert_eq!(runner.keyboard_keys(), [(0, 60)], "taken for an echo");
        host.clock = Some(start + Duration::from_millis(301));
        runtime.advance(1, &mut runner, &mut host).unwrap();
        assert!(runner.keyboard_keys().is_empty(), "control: {control}");
    }
}
