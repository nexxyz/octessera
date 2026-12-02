//! A One-Shot Retrig whose Gate outlasts its hit spacing keeps its hits evenly spaced on MIDI out
//! and, with Send MIDI `all`, on the internal synth its copies come from.

use super::*;
use crate::tests::support::FakeHost;
use crate::{HostMessage, PlaybackRuntime, RuntimeConfig};
use std::time::{Duration, Instant};

const MS: Duration = Duration::from_millis(1);

/// A scanning Sequencer at 120 BPM stepping every 12 pulses, Retrig 7 on its On, a lit tile on
/// every step and a One-Shot slot 0 with a 35 ms Gate, on MIDI or on a synth copied to MIDI.
fn ratcheting_runner(midi: bool) -> NativeRunner {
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
    instrument.gate.ms = 35;
    let layer = &mut runner.layers[0].link;
    layer.scan_mode = ScanMode::Scanning;
    layer.scan_axis = ScanAxis::Rows;
    layer.scan_unit = "1/8".into();
    layer.scan_sections = 1;
    layer.activate_slot = 0;
    layer.stable_slot = 0;
    scan_every_lit_step(layer);
    layer.note_preview = false;
    layer.activate_timing.retrigger_count = 7;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    for x in 0..GRID_WIDTH {
        device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": x }));
    }
    runner.sync_engine_runtime_config();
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

/// The stamps of the note-ons of the second step: on MIDI out, or on the internal lane.
fn second_step_note_ons(midi: bool) -> Vec<Instant> {
    let mut runner = ratcheting_runner(midi);
    assert_eq!(runner.transport.bpm, 120.0);
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: runner.transport.bpm,
        ..RuntimeConfig::default()
    });
    let mut host = FakeHost {
        clock: Some(Instant::now()),
        ..FakeHost::default()
    };
    input(
        &mut runtime,
        &mut runner,
        &mut host,
        json!({ "type": "button_s", "pressed": true }),
    );
    let mut stamps = Vec::new();
    while runner.transport.current_ppqn_pulse < 23 {
        host.clock = host.clock.map(|now| now + MS);
        runtime
            .advance_duration(MS, &mut runner, &mut host)
            .unwrap();
        if runner.transport.current_ppqn_pulse < 12 {
            host.midi_messages.clear();
            host.midi_message_at.clear();
            host.musical_events.clear();
            host.musical_event_at.clear();
        }
    }
    if midi {
        let messages = host.midi_messages.iter().zip(&host.midi_message_at);
        stamps.extend(
            messages
                .filter(|(bytes, _)| bytes[0] == 0x90)
                .map(|(_, at)| at.unwrap()),
        );
    } else {
        let events = host.musical_events.iter().zip(&host.musical_event_at);
        stamps.extend(
            events
                .filter(|(event, _)| matches!(event, MusicalEvent::NoteOn { .. }))
                .map(|(_, at)| at.unwrap()),
        );
    }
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
