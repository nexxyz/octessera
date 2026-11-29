use super::support::{canonical_oled_snapshot, set_runtime_playing, FakeHost, FakeRunner};
use crate::{
    CoreRunner, HostMessage, MusicalEvent, PlaybackRuntime, RunnerMessage, RuntimeAudioCommand,
    RuntimeConfig, RuntimeDispatchInput, RuntimePlatformEffect, RuntimeStatus, RuntimeStatusState,
    RuntimeTransportState, SyncSource,
};
use serde_json::json;
use std::time::Duration;

struct RuntimeTickRunner {
    response: Vec<RunnerMessage>,
}

impl CoreRunner for RuntimeTickRunner {
    fn send(&mut self, _message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        Ok(std::mem::take(&mut self.response))
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

fn running_status(current_ppqn_pulse: u64) -> RuntimeStatus {
    RuntimeStatus {
        state: RuntimeStatusState::Running,
        transport: RuntimeTransportState::Playing,
        current_ppqn_pulse,
        pending_resync: false,
        sync_source: SyncSource::Internal,
        message: None,
        error: None,
    }
}

#[test]
fn zero_pulse_runtime_tick_dispatches_without_snapshot_in_each_clock_state() {
    for (mut runtime, playing) in [
        (PlaybackRuntime::new(RuntimeConfig::default()), false),
        (
            PlaybackRuntime::new(RuntimeConfig {
                sync_source: SyncSource::External,
                ..RuntimeConfig::default()
            }),
            false,
        ),
        (PlaybackRuntime::new(RuntimeConfig::default()), true),
    ] {
        let mut runner = FakeRunner::default();
        let mut host = FakeHost::default();
        if playing {
            set_runtime_playing(&mut runtime, &mut host);
            runner.seen.clear();
        }

        let output = runtime
            .dispatch(
                RuntimeDispatchInput::HostMessage(HostMessage::TransportPulseStep {
                    pulses: 0,
                    source: runtime.config().sync_source.clone(),
                    at_ppqn_pulse: None,
                    request_snapshot: Some(false),
                }),
                &mut runner,
                &mut host,
            )
            .unwrap();

        assert!(matches!(
            runner.seen.as_slice(),
            [HostMessage::TransportPulseStep {
                pulses: 0,
                request_snapshot: Some(false),
                ..
            }]
        ));
        assert!(output
            .messages
            .iter()
            .all(|message| !matches!(message, RunnerMessage::Snapshot { .. })));
    }
}

#[test]
fn runtime_tick_omits_unchanged_presented_status() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    runtime
        .ingest_runner_messages(
            vec![RunnerMessage::RuntimeStatus {
                status: running_status(0),
            }],
            &mut host,
        )
        .unwrap();
    let mut runner = RuntimeTickRunner {
        response: vec![RunnerMessage::RuntimeStatus {
            status: running_status(0),
        }],
    };

    let output = runtime
        .dispatch_runtime_tick(&mut runner, &mut host)
        .unwrap();

    assert!(output
        .messages
        .iter()
        .all(|message| { !matches!(message, RunnerMessage::RuntimeStatus { .. }) }));
}

#[test]
fn runtime_tick_preserves_changed_presented_status() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    runtime
        .ingest_runner_messages(
            vec![RunnerMessage::RuntimeStatus {
                status: running_status(1),
            }],
            &mut host,
        )
        .unwrap();
    let mut runner = RuntimeTickRunner {
        response: vec![RunnerMessage::RuntimeStatus {
            status: running_status(0),
        }],
    };

    let output = runtime
        .dispatch_runtime_tick(&mut runner, &mut host)
        .unwrap();

    assert!(output.messages.iter().any(|message| {
        matches!(
            message,
            RunnerMessage::RuntimeStatus { status }
                if status.current_ppqn_pulse == 0
        )
    }));
}

#[test]
fn runtime_tick_preserves_non_status_output() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    runtime
        .ingest_runner_messages(
            vec![RunnerMessage::RuntimeStatus {
                status: running_status(0),
            }],
            &mut host,
        )
        .unwrap();
    let mut snapshot = canonical_oled_snapshot("tick output");
    snapshot["oledFrameRevision"] = json!(1);
    let mut runner = RuntimeTickRunner {
        response: vec![RunnerMessage::Snapshot { snapshot }],
    };

    let output = runtime
        .dispatch_runtime_tick(&mut runner, &mut host)
        .unwrap();

    assert!(output
        .messages
        .iter()
        .any(|message| { matches!(message, RunnerMessage::Snapshot { .. }) }));
}

#[test]
fn internal_clock_advances_runner_and_schedules_note_offs() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: true,
        midi_out_enabled: true,
        midi_out_internal_channels: u16::MAX,
    });
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);

    runtime.advance(500, &mut runner, &mut host).unwrap();

    assert!(matches!(
        runner.seen[0],
        HostMessage::TransportPulseStep { pulses: 24, .. }
    ));
    assert_eq!(host.midi_messages[0], vec![0x90, 60, 100]);
    assert_eq!(host.midi_messages[1], vec![0xF8]);
    assert_eq!(host.midi_messages.len(), 25);

    runtime.advance(30, &mut runner, &mut host).unwrap();
    assert!(host.midi_messages.contains(&vec![0x80, 60, 0]));
}

#[test]
fn internal_clock_preserves_sub_millisecond_transport_time() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: false,
        midi_out_internal_channels: u16::MAX,
    });
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);

    for _ in 0..100 {
        runtime
            .advance_duration(
                std::time::Duration::from_micros(8_900),
                &mut runner,
                &mut host,
            )
            .unwrap();
    }

    let pulses = runner
        .seen
        .iter()
        .filter_map(|message| match message {
            HostMessage::TransportPulseStep { pulses, .. } => Some(*pulses),
            _ => None,
        })
        .sum::<u32>();
    assert_eq!(pulses, 42);
}

#[test]
fn internal_musical_events_use_host_audio_path_and_forward_audio_commands() {
    struct InternalRunner;

    impl CoreRunner for InternalRunner {
        fn send(&mut self, _message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
            Ok(vec![
                RunnerMessage::MusicalEvents {
                    events: vec![MusicalEvent::NoteOn {
                        channel: 0,
                        note: 60,
                        velocity: 100,
                        duration_ms: None,
                    }],
                },
                RunnerMessage::AudioCommands {
                    commands: vec![RuntimeAudioCommand::SetSynthParam {
                        instrument_slot: 0,
                        generation: 0,
                        path: "oscillator.pitch".into(),
                        value: 440.0,
                    }],
                },
            ])
        }

        fn send_system_store_result(
            &mut self,
            _message: HostMessage,
        ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
            Ok((Vec::new(), None))
        }
    }

    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        midi_out_enabled: false,
        ..RuntimeConfig::default()
    });
    let mut runner = InternalRunner;
    let mut host = FakeHost::default();

    set_runtime_playing(&mut runtime, &mut host);
    runtime.advance(500, &mut runner, &mut host).unwrap();

    assert_eq!(
        host.musical_events,
        vec![MusicalEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
            duration_ms: None,
        }]
    );
    assert!(host.midi_messages.is_empty());
    assert_eq!(
        host.audio_commands,
        vec![RuntimeAudioCommand::SetSynthParam {
            instrument_slot: 0,
            generation: 0,
            path: "oscillator.pitch".into(),
            value: 440.0,
        }]
    );
}

/// Send MIDI copies a One-Shot internal note with its Gate; a note-off that cuts the note before
/// its Gate ends cuts the copy too, once, and leaves no note-off scheduled.
#[test]
fn a_cut_one_shot_note_cuts_its_send_midi_copy() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: u16::MAX,
    });
    let mut host = FakeHost::default();
    let events = |event| {
        vec![RunnerMessage::MusicalEvents {
            events: vec![event],
        }]
    };
    let note_on = MusicalEvent::NoteOn {
        channel: 1,
        note: 64,
        velocity: 90,
        duration_ms: Some(500),
    };
    let note_off = MusicalEvent::NoteOff {
        channel: 1,
        note: 64,
    };
    runtime
        .ingest_runner_messages(events(note_on), &mut host)
        .unwrap();
    runtime
        .ingest_runner_messages(events(note_off), &mut host)
        .unwrap();

    assert_eq!(host.midi_messages, [vec![0x91, 64, 90], vec![0x81, 64, 0]]);
    assert!(!runtime.has_scheduled_midi());
}

#[test]
fn midi_only_events_send_midi_without_host_audio_and_schedule_note_off() {
    struct MidiOnlyRunner;

    impl CoreRunner for MidiOnlyRunner {
        fn send(&mut self, _message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
            Ok(vec![RunnerMessage::MidiEvents {
                events: vec![MusicalEvent::NoteOn {
                    channel: 1,
                    note: 64,
                    velocity: 90,
                    duration_ms: Some(30),
                }],
            }])
        }

        fn send_system_store_result(
            &mut self,
            _message: HostMessage,
        ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
            Ok((Vec::new(), None))
        }
    }

    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: u16::MAX,
    });
    let mut runner = MidiOnlyRunner;
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);

    runtime.advance(500, &mut runner, &mut host).unwrap();
    for _ in 0..60 {
        runtime
            .advance_duration(Duration::from_micros(500), &mut runner, &mut host)
            .unwrap();
    }

    assert!(host.musical_events.is_empty());
    assert_eq!(host.midi_messages[0], vec![0x91, 64, 90]);
    assert!(host.midi_messages.contains(&vec![0x81, 64, 0]));
}

#[test]
fn external_midi_realtime_bytes_preserve_clock_control_order() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::External,
        midi_clock_out_enabled: true,
        midi_out_enabled: true,
        midi_out_internal_channels: u16::MAX,
    });
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();

    runtime
        .handle_midi_realtime_bytes(
            &[0xF8, 0xF8, 0xFA, 0xF8, 0xFB, 0xF8, 0xFC],
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert_eq!(runner.seen.len(), 6);
    assert!(matches!(
        runner.seen[0],
        HostMessage::MidiRealtimeClock { pulses: 2 }
    ));
    assert!(matches!(runner.seen[1], HostMessage::MidiRealtimeStart));
    assert!(matches!(
        runner.seen[2],
        HostMessage::MidiRealtimeClock { pulses: 1 }
    ));
    assert!(matches!(runner.seen[3], HostMessage::MidiRealtimeContinue));
    assert!(matches!(
        runner.seen[4],
        HostMessage::MidiRealtimeClock { pulses: 1 }
    ));
    assert!(matches!(runner.seen[5], HostMessage::MidiRealtimeStop));
    assert!(host.midi_messages.is_empty());
}

#[test]
fn host_effect_results_round_trip_back_into_runner() {
    struct EffectRunner;

    impl CoreRunner for EffectRunner {
        fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
            match message {
                HostMessage::TransportPulseStep { .. } => {
                    Ok(vec![RunnerMessage::PlatformEffects {
                        effects: vec![RuntimePlatformEffect::StoreListPresets],
                    }])
                }
                HostMessage::RuntimeResult { result } => {
                    let mut snapshot = canonical_oled_snapshot("round trip");
                    snapshot["roundTrip"] = serde_json::to_value(result).unwrap();
                    Ok(vec![RunnerMessage::Snapshot { snapshot }])
                }
                _ => Ok(vec![]),
            }
        }

        fn send_system_store_result(
            &mut self,
            _message: HostMessage,
        ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
            Ok((Vec::new(), None))
        }
    }

    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = EffectRunner;
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);

    runtime.advance(500, &mut runner, &mut host).unwrap();

    assert_eq!(host.effects, vec![RuntimePlatformEffect::StoreListPresets]);
    assert!(runtime.last_snapshot().is_some_and(|snapshot| {
        snapshot["roundTrip"]
            == json!({
                "type": "identified",
                "requestId": "platform-1",
                "revision": null,
                "result": {
                    "type": "list_presets_result",
                    "names": ["Factory", "Live Set"]
                }
            })
            && snapshot["oledFrameRevision"]
                .as_u64()
                .is_some_and(|revision| revision > 0)
    }));
}

#[test]
fn dispatch_consumes_native_runtime_config_publication() {
    struct ConfigRunner;

    impl CoreRunner for ConfigRunner {
        fn send(&mut self, _message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
            Ok(vec![RunnerMessage::RuntimeConfigChanged {
                config: RuntimeConfig {
                    bpm: 93.5,
                    sync_source: SyncSource::External,
                    midi_clock_out_enabled: true,
                    midi_out_enabled: true,
                    midi_out_internal_channels: u16::MAX,
                },
            }])
        }

        fn send_system_store_result(
            &mut self,
            _message: HostMessage,
        ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
            Ok((Vec::new(), None))
        }
    }

    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = ConfigRunner;
    let mut host = FakeHost::default();

    runtime
        .dispatch(
            crate::RuntimeDispatchInput::HostMessage(HostMessage::DeviceInput {
                input: json!({ "type": "other" }),
                request_snapshot: None,
            }),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert_eq!(
        runtime.config(),
        &RuntimeConfig {
            bpm: 93.5,
            sync_source: SyncSource::External,
            midi_clock_out_enabled: true,
            midi_out_enabled: true,
            midi_out_internal_channels: u16::MAX,
        }
    );
}
