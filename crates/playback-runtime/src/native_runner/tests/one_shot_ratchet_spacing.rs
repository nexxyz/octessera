//! One-Shot note timing on MIDI out and, with Send MIDI `all`, on the internal synth its copies
//! come from: a Retrig whose Gate outlasts its hit spacing keeps its hits evenly spaced, every
//! hit's Gate is as long as the others, and a catch-up read ends its notes on time.

use super::*;
use crate::tests::support::FakeHost;
use crate::{HostMessage, PlaybackRuntime, RuntimeConfig};
use std::time::{Duration, Instant};

const MS: Duration = Duration::from_millis(1);
const PULSE: Duration = Duration::from_nanos(20_833_334);
const DELAY: Duration = Duration::from_millis(8);

/// A scanning Sequencer at 120 BPM stepping every 12 pulses, `retrig` on its On, a lit tile on
/// every step and a One-Shot slot 0 with a `gate_ms` Gate, on MIDI or on a synth copied to MIDI.
fn ratcheting_runner(midi: bool, retrig: u8, gate_ms: u16) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.test_set_midi_enabled(true);
    runner.midi.output_id = Some("out-1".into());
    runner.midi.send_instruments = MidiSendInstruments::All;
    let instrument = &mut runner.instruments[0];
    if midi {
        instrument.kind = InstrumentType::Midi;
        instrument.midi_enabled = true;
        instrument.midi_channel = 1;
    }
    instrument.note_behavior = NoteBehavior::Oneshot;
    instrument.gate.ms = gate_ms;
    let layer = &mut runner.layers[0].link;
    layer.scan_mode = ScanMode::Scanning;
    layer.scan_axis = ScanAxis::Rows;
    layer.scan_unit = "1/8".into();
    layer.scan_sections = 1;
    layer.activate.slot = 0;
    layer.stable.slot = 0;
    scan_every_lit_step(layer);
    layer.note_preview = false;
    layer.stamp_every_tile("0", retrig);
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    for x in 0..GRID_WIDTH {
        device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": x }));
    }
    runner
}

fn input(
    runtime: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut FakeHost,
    input: Value,
) {
    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input,
                request_snapshot: None,
            },
            runner,
            host,
        )
        .unwrap();
}

/// A runtime playing `runner` from its Start, with the host clock moving along.
fn started(runner: &mut NativeRunner) -> (PlaybackRuntime, FakeHost) {
    assert_eq!(runner.transport.bpm, 120.0);
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: runner.transport.bpm,
        ..RuntimeConfig::default()
    });
    runtime.set_sequenced_output_delay(DELAY);
    let mut host = FakeHost {
        clock: Some(Instant::now()),
        ..FakeHost::default()
    };
    input(
        &mut runtime,
        runner,
        &mut host,
        json!({ "type": "button_s", "pressed": true }),
    );
    (runtime, host)
}

fn advance(
    runtime: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut FakeHost,
    by: Duration,
) {
    host.clock = host.clock.map(|now| now + by);
    runtime.advance_duration(by, runner, host).unwrap();
}

fn clear(host: &mut FakeHost) {
    host.midi_messages.clear();
    host.midi_message_at.clear();
    host.musical_events.clear();
    host.musical_event_at.clear();
}

/// The MIDI out stamps of the messages whose status is `status`.
fn midi_stamps(host: &FakeHost, status: u8) -> Vec<Instant> {
    let messages = host.midi_messages.iter().zip(&host.midi_message_at);
    messages
        .filter(|(bytes, _)| bytes[0] & 0xF0 == status)
        .map(|(_, at)| at.unwrap())
        .collect()
}

/// What the host sees of the second step, from pulse 12 until pulse 24.
fn second_step(runner: &mut NativeRunner) -> FakeHost {
    let (mut runtime, mut host) = started(runner);
    while runner.transport.current_ppqn_pulse < 24 {
        advance(&mut runtime, runner, &mut host, MS);
        if runner.transport.current_ppqn_pulse < 12 {
            clear(&mut host);
        }
    }
    host
}

/// The stamps of the note-ons of the second step: on MIDI out, or on the internal lane.
fn second_step_note_ons(midi: bool) -> Vec<Instant> {
    let host = second_step(&mut ratcheting_runner(midi, 7, 35));
    let mut stamps = if midi {
        midi_stamps(&host, 0x90)
    } else {
        let events = host.musical_events.iter().zip(&host.musical_event_at);
        events
            .filter(|(event, _)| matches!(event, MusicalEvent::NoteOn { .. }))
            .map(|(_, at)| at.unwrap())
            .collect()
    };
    stamps.truncate(8);
    stamps
}

/// Retrig 7 on a 250 ms step plays eight hits, each 31.25 ms after the one before, though each
/// hit's 35 ms Gate outlasts that spacing.
#[test]
fn a_one_shot_retrig_longer_than_its_spacing_stays_evenly_spaced() {
    for midi in [true, false] {
        let stamps = second_step_note_ons(midi);
        assert_eq!(stamps.len(), 8, "midi {midi}: {stamps:?}");
        let spacings = stamps.windows(2).map(|pair| pair[1] - pair[0]);
        for spacing in spacings {
            let off = spacing.abs_diff(Duration::from_micros(31_250));
            assert!(off < Duration::from_micros(1), "midi {midi}: {stamps:?}");
        }
    }
}

/// Retrig 7 with a 25 ms Gate, which ends inside the 31.25 ms to the next hit: every hit's
/// note-off goes out 25 ms after its note-on, before the next hit's.
#[test]
fn a_one_shot_retrig_gives_every_hit_the_same_gate() {
    for midi in [true, false] {
        let host = second_step(&mut ratcheting_runner(midi, 7, 25));
        // The wire's order: by stamp, then, as the sender keeps it, by hand-over.
        let mut on_wire = host
            .midi_messages
            .iter()
            .zip(&host.midi_message_at)
            .enumerate()
            .map(|(handed, (bytes, at))| (at.unwrap(), handed, bytes[0] & 0xF0))
            .filter(|(_, _, status)| matches!(status, 0x80 | 0x90))
            .collect::<Vec<_>>();
        on_wire.sort();
        assert!(on_wire.len() >= 16, "midi {midi}: {on_wire:?}");
        for (hit, pair) in on_wire.chunks(2).take(8).enumerate() {
            let [(on, _, 0x90), (off, _, 0x80)] = pair else {
                panic!("midi {midi}: hit {hit} is not a note-on then its note-off: {on_wire:?}");
            };
            assert_eq!(*off - *on, MS * 25, "midi {midi}: hit {hit}");
        }
    }
}

/// The MIDI out messages from the `sent`th on, each with when it leaves the timed sender: at its
/// stamp, or at once when that is already past at the host clock they were handed over at.
fn wire_times(host: &FakeHost, sent: usize) -> Vec<(u8, Instant)> {
    let messages = host.midi_messages[sent..].iter();
    let stamps = host.midi_message_at[sent..].iter();
    let now = host.clock.unwrap();
    messages
        .zip(stamps)
        .map(|(bytes, at)| (bytes[0] & 0xF0, at.unwrap().max(now)))
        .collect()
}

/// A One-Shot with a `gate_ms` Gate struck once in one read of `read`, `pulses` pulses from
/// pulse `from`: how long its note-off leaves the sender after its note-on.
fn wire_gate(midi: bool, from: u64, read: Duration, pulses: u64, gate_ms: u16) -> Duration {
    let mut runner = ratcheting_runner(midi, 0, gate_ms);
    let (mut runtime, mut host) = started(&mut runner);
    while runner.transport.current_ppqn_pulse < from {
        advance(&mut runtime, &mut runner, &mut host, MS);
    }
    clear(&mut host);
    advance(&mut runtime, &mut runner, &mut host, read);
    assert_eq!(
        runner.transport.current_ppqn_pulse - from,
        pulses,
        "midi {midi}"
    );
    let mut wire = wire_times(&host, 0);
    let started = host.clock.unwrap();
    while !wire.iter().any(|(status, _)| *status == 0x80) {
        assert!(
            host.clock.unwrap() - started < Duration::from_secs(1),
            "midi {midi}"
        );
        let sent = host.midi_messages.len();
        advance(&mut runtime, &mut runner, &mut host, MS);
        wire.extend(wire_times(&host, sent));
    }
    let at = |status| wire.iter().find(|(sent, _)| *sent == status).unwrap().1;
    let ons = wire.iter().filter(|(status, _)| *status == 0x90).count();
    assert_eq!(ons, 1, "midi {midi}: {wire:?}");
    at(0x80) - at(0x90)
}

fn assert_full_gate(midi: bool, gate: Duration, wire_gate: Duration) {
    assert!(wire_gate.abs_diff(gate) < MS, "midi {midi}: {wire_gate:?}");
}

/// A catch-up read of 10 pulses strikes a note at its fourth pulse: the note sounds its full Gate
/// from when its note-on goes out, neither as long as the read nor cut short.
#[test]
fn a_one_shot_struck_in_a_catch_up_read_keeps_its_gate() {
    for midi in [true, false] {
        let wire = wire_gate(midi, 8, PULSE * 10, 10, 35);
        assert_full_gate(midi, MS * 35, wire);
    }
}

/// A stall of 30 pulses, whose last pulse is the one that strikes: the note sounds its full Gate,
/// not a whole stall longer.
#[test]
fn a_one_shot_struck_at_the_end_of_a_stall_keeps_its_gate() {
    for midi in [true, false] {
        let wire = wire_gate(midi, 6, PULSE * 30, 30, 35);
        assert_full_gate(midi, MS * 35, wire);
    }
}

/// A one-pulse read 19 ms after its pulse, as a slow OLED frame brings it, strikes a 10 ms Gate
/// note already late: it still sounds its full 10 ms.
#[test]
fn a_short_one_shot_struck_late_keeps_its_gate() {
    for midi in [true, false] {
        let wire = wire_gate(midi, 11, PULSE + MS * 19, 1, 10);
        assert_full_gate(midi, MS * 10, wire);
    }
}

/// Retrig 4 on a slow 12-pulse step sends its hit at pulse 4.8 ahead at pulse 4. A CC then
/// raises the tempo until the next hit is out, at pulse `drop`, which is due before the waiting
/// one: every note-on still gets its note-off within its Gate. So does each turn of an Arp at
/// 1/64, every other one of which falls between two pulses.
#[test]
fn a_hit_a_tempo_rise_lets_the_next_one_catch_up_with_still_ends() {
    for (midi, arp, drop, gate_ms) in [
        (true, ArpMode::None, 19, 10),
        (false, ArpMode::None, 19, 10),
        (true, ArpMode::Up, 18, 19),
        (false, ArpMode::Up, 18, 19),
    ] {
        let mut runner = ratcheting_runner(midi, 4, 10);
        if arp != ArpMode::None {
            runner.instruments[0].note_behavior = NoteBehavior::Hold;
            let link = &mut runner.layers[0].link;
            link.stamp_every_tile("0", 0);
            link.arp.mode = arp;
            link.arp.speed = ArpSpeed::from_wire_name("1/64").unwrap();
            link.arp.gate_pct = 20;
        }
        super::tempo_modulation::map_cc(&mut runner, 0, "transport.bpm");
        let (mut runtime, mut host) = started(&mut runner);
        clear(&mut host);
        for (value, pulse) in [(0, 12), (0, 16), (127, drop), (0, 36)] {
            let change = crate::MidiControlChange::parse(&[0xB0, 1, value]).unwrap();
            runtime
                .dispatch_host_message(change.into(), &mut runner, &mut host)
                .unwrap();
            while runner.transport.current_ppqn_pulse < pulse {
                advance(&mut runtime, &mut runner, &mut host, MS);
            }
        }
        let ons = midi_stamps(&host, 0x90);
        let mut ends = midi_stamps(&host, 0x80);
        ends.sort();
        assert!(ons.len() > 10, "midi {midi}, {arp:?}: {ons:?}");
        for on in &ons[..ons.len() - 1] {
            let end = ends.iter().find(|end| *end >= on);
            assert!(
                end.is_some_and(|end| *end - *on <= MS * gate_ms),
                "midi {midi}, {arp:?}: {on:?} ends {end:?}"
            );
        }
    }
}
