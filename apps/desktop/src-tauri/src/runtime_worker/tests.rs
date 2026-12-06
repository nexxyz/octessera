use super::commands::{include_shown_oled_frame, restart_advance_clock_on_play_change};
use super::queue::{queue_by_priority, run_command_batch, BatchStep};
use super::{
    advance_runtime_clock, observe_accepted_snapshot_revision, periodic_snapshot_due,
    timed_display_snapshot_due, xy_glide_tick_due, WorkerCommand, PLAYING_SNAPSHOT_INTERVAL_MS,
};
use crate::types::encode_runtime_responses;
use playback_runtime::{
    CoreRunner, HostAdapter, HostMessage, MusicalEvent, NativeRunner, NativeRunnerConfig,
    PlaybackRuntime, RunnerMessage, RuntimeAdapterError, RuntimeConfig, RuntimeErrorCode,
    RuntimeErrorDomain, RuntimeErrorMetadata, RuntimeOperation, RuntimePlatformRequest,
    RuntimeRecovery, RuntimeStatus, RuntimeStatusState, RuntimeTransportState, SyncSource,
};
use serde_json::json;
use std::collections::VecDeque;
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[test]
fn desktop_xy_glide_tick_decision_is_bounded_and_deadline_driven() {
    let start = Instant::now();
    assert!(!xy_glide_tick_due(
        start + Duration::from_millis(7),
        start,
        Some(start + Duration::from_millis(10)),
    ));
    assert!(xy_glide_tick_due(
        start + Duration::from_millis(8),
        start,
        Some(start + Duration::from_millis(10)),
    ));
    assert!(!xy_glide_tick_due(
        start + Duration::from_millis(8),
        start,
        None,
    ));
}

#[test]
fn a_failing_command_does_not_drop_the_rest_of_its_batch_or_the_exit_flush() {
    let (tx, rx) = mpsc::channel();
    let (failing_reply, _) = mpsc::channel();
    let (later_reply, _) = mpsc::channel();
    let (exit_done, _) = mpsc::channel();
    tx.send(WorkerCommand::Dispatch(
        HostMessage::MidiRealtimeStart,
        later_reply,
    ))
    .unwrap();
    tx.send(WorkerCommand::PrepareExit(exit_done)).unwrap();
    let mut steps = Vec::new();

    let errors = run_command_batch(
        WorkerCommand::Dispatch(HostMessage::MidiRealtimeStop, failing_reply),
        &rx,
        |step| {
            let name = match step {
                BatchStep::Advance => "advance",
                BatchStep::Command(WorkerCommand::Dispatch(HostMessage::MidiRealtimeStop, _)) => {
                    steps.push("stop");
                    return Err("stop failed".into());
                }
                BatchStep::Command(WorkerCommand::Dispatch(..)) => "start",
                BatchStep::Command(WorkerCommand::PrepareExit(_)) => "exit",
                BatchStep::Command(_) => "other",
            };
            steps.push(name);
            Ok(())
        },
    );

    assert_eq!(
        steps,
        ["advance", "stop", "advance", "start", "advance", "exit", "advance"]
    );
    assert_eq!(errors, ["stop failed"]);
}

#[test]
fn worker_command_priority_separates_midi_realtime_notes_and_control_changes_from_normal_work() {
    let (dispatch_tx, _) = mpsc::channel();
    let mut realtime = Vec::new();
    let mut control_changes = playback_runtime::MidiControlChangeBatch::default();
    let mut normal = VecDeque::new();

    queue_by_priority(
        WorkerCommand::Dispatch(playback_runtime::HostMessage::MidiRealtimeStop, dispatch_tx),
        &mut realtime,
        &mut control_changes,
        &mut normal,
    );
    for value in [10, 20, 30] {
        queue_by_priority(
            WorkerCommand::NativeMidiControlChange(
                playback_runtime::MidiControlChange::parse(&[0xB0, 74, value]).unwrap(),
            ),
            &mut realtime,
            &mut control_changes,
            &mut normal,
        );
    }
    queue_by_priority(
        WorkerCommand::NativeMidiRealtime(vec![0xF8], Instant::now()),
        &mut realtime,
        &mut control_changes,
        &mut normal,
    );
    queue_by_priority(
        WorkerCommand::NativeMidiNote(playback_runtime::MidiNote::parse(&[0x90, 60, 100]).unwrap()),
        &mut realtime,
        &mut control_changes,
        &mut normal,
    );

    assert_eq!(realtime.len(), 2);
    assert_eq!(normal.len(), 1);
    assert!(matches!(realtime[0], WorkerCommand::NativeMidiRealtime(..)));
    assert!(matches!(realtime[1], WorkerCommand::NativeMidiNote(..)));
    assert!(matches!(normal[0], WorkerCommand::Dispatch(_, _)));
    let control_changes = control_changes.into_iter().collect::<Vec<_>>();
    assert_eq!(control_changes.len(), 1);
    assert_eq!(control_changes[0].value, 30);
}

#[test]
fn playing_snapshot_interval_is_coalesced_beyond_frame_rate() {
    let interval_ms = PLAYING_SNAPSHOT_INTERVAL_MS;
    let refresh_ms = crate::types::RUNTIME_UI_REFRESH_MS;
    assert!(interval_ms > 16);
    assert!(interval_ms <= refresh_ms);
}

#[test]
fn accepted_snapshot_resets_periodic_cadence_but_preserves_one_native_deadline() {
    let start = Instant::now();
    let mut cadence_at = start;
    let mut observed_revision = 0;
    observe_accepted_snapshot_revision(
        start + Duration::from_millis(10),
        &mut cadence_at,
        &mut observed_revision,
        1,
    );
    assert!(!periodic_snapshot_due(
        start + Duration::from_millis(59),
        cadence_at,
        Duration::from_millis(50)
    ));
    assert!(periodic_snapshot_due(
        start + Duration::from_millis(60),
        cadence_at,
        Duration::from_millis(50)
    ));

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    let deadline = runner
        .next_timed_display_snapshot_deadline_after(Some(cadence_at))
        .expect("start should create a native display deadline");
    assert!(!timed_display_snapshot_due(
        deadline - Duration::from_nanos(1),
        cadence_at,
        &runner
    ));
    assert!(timed_display_snapshot_due(deadline, cadence_at, &runner));

    observe_accepted_snapshot_revision(deadline, &mut cadence_at, &mut observed_revision, 2);
    assert!(!timed_display_snapshot_due(deadline, cadence_at, &runner));
}

#[test]
fn failed_native_expiry_does_not_advance_desktop_cadence_until_retry() {
    let start = Instant::now();
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = WorkerTestHost::default();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.test_set_display_time(start);
    playback
        .dispatch_host_message(HostMessage::MidiRealtimeStart, &mut runner, &mut host)
        .unwrap();

    let mut cadence_at = start;
    let mut observed_revision = 0;
    observe_accepted_snapshot_revision(
        start,
        &mut cadence_at,
        &mut observed_revision,
        playback.last_snapshot_revision(),
    );
    let deadline = runner
        .next_timed_display_snapshot_deadline_after(Some(cadence_at))
        .expect("start should create a native display deadline");
    runner.test_set_display_time(deadline);
    let accepted_revision_before_failure = playback.last_snapshot_revision();
    runner.test_fail_next_snapshot();
    let expiry = HostMessage::TransportPulseStep {
        pulses: 0,
        source: SyncSource::Internal,
        at_ppqn_pulse: None,
        request_snapshot: Some(false),
    };

    assert!(runner.send(expiry.clone()).is_err());
    observe_accepted_snapshot_revision(
        deadline,
        &mut cadence_at,
        &mut observed_revision,
        playback.last_snapshot_revision(),
    );
    assert_eq!(
        playback.last_snapshot_revision(),
        accepted_revision_before_failure
    );
    assert!(timed_display_snapshot_due(deadline, cadence_at, &runner));

    let retry = runner.send(expiry).unwrap();
    let snapshot_count = retry
        .iter()
        .filter(|message| matches!(message, RunnerMessage::Snapshot { .. }))
        .count();
    assert_eq!(snapshot_count, 1);
    playback.ingest_runner_messages(retry, &mut host).unwrap();
    observe_accepted_snapshot_revision(
        deadline,
        &mut cadence_at,
        &mut observed_revision,
        playback.last_snapshot_revision(),
    );
    assert!(playback.last_snapshot_revision() > accepted_revision_before_failure);
    assert!(!timed_display_snapshot_due(deadline, cadence_at, &runner));
}

#[derive(Default)]
struct WorkerTestHost {
    midi_messages: Vec<Vec<u8>>,
}

impl HostAdapter for WorkerTestHost {
    fn handle_musical_event(
        &mut self,
        _event: &MusicalEvent,
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn handle_platform_effect(
        &mut self,
        _request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        Ok(Vec::new())
    }

    fn handle_audio_command(
        &mut self,
        _command: &playback_runtime::RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn handle_midi_message(
        &mut self,
        bytes: &[u8],
        _at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.midi_messages.push(bytes.to_vec());
        Ok(())
    }

    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        self.handle_midi_message(&[0xFC], None)?;
        for channel in 0..16_u8 {
            self.handle_midi_message(&[0xB0 | channel, 120, 0], None)?;
            self.handle_midi_message(&[0xB0 | channel, 123, 0], None)?;
        }
        Ok(())
    }
}

#[test]
fn worker_emits_typed_fault_over_fresh_trusted_snapshot() {
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = WorkerTestHost::default();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let seed = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 0,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(true),
        })
        .unwrap();
    playback.ingest_runner_messages(seed, &mut host).unwrap();

    playback.latch_error(RuntimeErrorMetadata {
        domain: RuntimeErrorDomain::Audio,
        code: RuntimeErrorCode::OperationFailed,
        operation: RuntimeOperation::AudioCommand,
        recovery: RuntimeRecovery::RetainLastGood,
        request_id: Some("audio-request".into()),
        revision: Some(9),
        message: Some("queue full".into()),
        preset_name: None,
    });
    let fresh = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 1,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(true),
        })
        .unwrap();
    let output = playback
        .ingest_runner_messages_with_output(fresh, &mut host)
        .unwrap();
    let values = encode_runtime_responses(output.messages).unwrap();

    let frame_index = values
        .iter()
        .position(|value| value["type"] == "oled_frame")
        .expect("fault output should include an OLED frame");
    let snapshot_index = values
        .iter()
        .position(|value| value["type"] == "snapshot")
        .expect("fault output should include a snapshot");
    assert!(frame_index < snapshot_index);
    let frame_revision = values[frame_index]["revision"]
        .as_u64()
        .expect("OLED frame revision should be positive");
    assert!(frame_revision > 0);
    assert_eq!(
        values[snapshot_index]["snapshot"]["oledFrameRevision"],
        frame_revision
    );
    assert_eq!(
        values[snapshot_index]["snapshot"]["runtimeError"]["revision"],
        9
    );
    assert!(values.iter().any(|value| {
        value["type"] == "runtime_status"
            && value["status"]["error"]["operation"] == "audio_command"
            && value["status"]["error"]["requestId"] == "audio-request"
    }));
    assert!(playback.last_good_snapshot().is_some());
}

#[test]
fn worker_rejects_non_object_snapshot_without_panic_or_raw_output() {
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = WorkerTestHost::default();
    let output = playback
        .ingest_runner_messages_with_output(
            vec![RunnerMessage::Snapshot {
                snapshot: json!(false),
            }],
            &mut host,
        )
        .unwrap();
    let values = encode_runtime_responses(output.messages).unwrap();

    assert!(values.iter().all(|value| value["type"] != "audio_error"));
    assert!(output
        .follow_ups
        .iter()
        .any(|message| matches!(message, HostMessage::TransportStop)));
    assert_eq!(host.midi_messages.len(), 33);
    assert!(playback.last_good_snapshot().is_none());
}

/// A lost Notes In port's All Notes Off runs in arrival order with the keys, so a key struck on
/// the next port right after it stays down.
#[test]
fn all_notes_off_runs_in_arrival_order_with_the_keys() {
    let (tx, rx) = mpsc::channel();
    tx.send(WorkerCommand::NativeMidiNote(
        playback_runtime::MidiNote::parse(&[0x90, 62, 100]).unwrap(),
    ))
    .unwrap();
    let mut steps = Vec::new();

    run_command_batch(
        WorkerCommand::NativeMidiControlChange(
            playback_runtime::MidiControlChange::parse(&[0xB0, 123, 0]).unwrap(),
        ),
        &rx,
        |step| {
            match step {
                BatchStep::Command(WorkerCommand::NativeMidiControlChange(_)) => steps.push("off"),
                BatchStep::Command(WorkerCommand::NativeMidiNote(_)) => steps.push("key"),
                _ => {}
            }
            Ok(())
        },
    );

    assert_eq!(steps, ["off", "key"]);
}

/// The runtime sent the frame on show before the UI listened, so the UI's start reply carries it.
#[test]
fn the_start_reply_carries_the_oled_frame_already_sent() {
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = WorkerTestHost::default();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let step = HostMessage::TransportPulseStep {
        pulses: 0,
        source: SyncSource::Internal,
        at_ppqn_pulse: None,
        request_snapshot: Some(true),
    };
    let is_frame = |message: &RunnerMessage| matches!(message, RunnerMessage::OledFrame { .. });
    let startup = playback
        .ingest_runner_messages_with_output(runner.send(step.clone()).unwrap(), &mut host)
        .unwrap();
    assert!(startup.messages.iter().any(is_frame));
    let mut reply = playback
        .ingest_runner_messages_with_output(runner.send(step).unwrap(), &mut host)
        .unwrap()
        .messages;
    assert!(!reply.iter().any(is_frame));

    include_shown_oled_frame(&playback, &mut reply);
    include_shown_oled_frame(&playback, &mut reply);

    assert_eq!(reply.iter().filter(|message| is_frame(message)).count(), 1);
    let values = encode_runtime_responses(reply).unwrap();
    let frame_index = values
        .iter()
        .position(|value| value["type"] == "oled_frame")
        .unwrap();
    let snapshot_index = values
        .iter()
        .position(|value| value["type"] == "snapshot")
        .unwrap();
    assert!(frame_index < snapshot_index);
    assert_eq!(
        values[frame_index]["revision"],
        values[snapshot_index]["snapshot"]["oledFrameRevision"]
    );
}

fn transport_status(transport: RuntimeTransportState) -> RunnerMessage {
    RunnerMessage::RuntimeStatus {
        status: RuntimeStatus {
            state: match transport {
                RuntimeTransportState::Playing => RuntimeStatusState::Running,
                RuntimeTransportState::Paused => RuntimeStatusState::Paused,
                RuntimeTransportState::Stopped => RuntimeStatusState::Idle,
            },
            transport,
            current_ppqn_pulse: 7,
            pending_resync: false,
            sync_source: SyncSource::Internal,
            message: None,
            error: None,
        },
    }
}

/// A One-Shot MIDI note sounding at Pause, or played while stopped, ends after its Gate while
/// the transport rests, and the worker's clock advance leaves the transport where it was.
#[test]
fn a_resting_transport_still_ends_a_one_shot_midi_note_after_its_gate() {
    for rest in [
        RuntimeTransportState::Paused,
        RuntimeTransportState::Stopped,
    ] {
        let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
        let mut host = WorkerTestHost::default();
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let note_on = RunnerMessage::MidiEvents {
            events: vec![MusicalEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
                duration_ms: Some(100),
            }],
        };
        let sequence = if rest == RuntimeTransportState::Paused {
            vec![
                transport_status(RuntimeTransportState::Playing),
                note_on,
                transport_status(rest.clone()),
            ]
        } else {
            vec![transport_status(rest.clone()), note_on]
        };
        playback
            .ingest_runner_messages(sequence, &mut host)
            .unwrap();
        let start = Instant::now();
        let mut last_advance_at = start;
        let is_note_off = |bytes: &Vec<u8>| bytes[..] == [0x80, 60, 0];

        advance_runtime_clock(
            &mut playback,
            &mut runner,
            &mut host,
            &mut last_advance_at,
            start,
            start + Duration::from_millis(50),
        )
        .unwrap();
        assert!(!host.midi_messages.iter().any(is_note_off), "{rest:?}");
        advance_runtime_clock(
            &mut playback,
            &mut runner,
            &mut host,
            &mut last_advance_at,
            start,
            start + Duration::from_millis(120),
        )
        .unwrap();

        assert!(
            host.midi_messages.iter().any(is_note_off),
            "{rest:?}: {:?}",
            host.midi_messages
        );
        let status = playback.last_status().unwrap();
        assert_eq!(status.transport, rest);
        assert_eq!(status.current_ppqn_pulse, 7);
    }
}

/// Commands arriving every 2 ms while the transport rests, as from an XY drag, an encoder or
/// presentation metrics, leave the worker's advance clock running, so a One-Shot MIDI note
/// sounding at Pause still ends after its Gate.
#[test]
fn commands_at_rest_do_not_hold_back_a_one_shot_midi_end() {
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = WorkerTestHost::default();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let sequence = vec![
        transport_status(RuntimeTransportState::Playing),
        RunnerMessage::MidiEvents {
            events: vec![MusicalEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
                duration_ms: Some(100),
            }],
        },
        transport_status(RuntimeTransportState::Paused),
    ];
    playback
        .ingest_runner_messages(sequence, &mut host)
        .unwrap();
    let start = Instant::now();
    let mut last_advance_at = start;

    for tick in 1..=100_u64 {
        let command_at = start + Duration::from_millis(tick * 2);
        restart_advance_clock_on_play_change(&mut last_advance_at, false, false, command_at);
        advance_runtime_clock(
            &mut playback,
            &mut runner,
            &mut host,
            &mut last_advance_at,
            start,
            command_at + Duration::from_micros(50),
        )
        .unwrap();
    }

    assert!(
        host.midi_messages
            .iter()
            .any(|bytes| bytes[..] == [0x80, 60, 0]),
        "{:?}",
        host.midi_messages
    );
}

/// Resume restarts the advance clock, so the time spent paused never reaches the playing clock.
#[test]
fn a_play_state_change_restarts_the_advance_clock() {
    let start = Instant::now();
    let resumed_at = start + Duration::from_secs(5);
    let mut last_advance_at = start;
    restart_advance_clock_on_play_change(&mut last_advance_at, false, true, resumed_at);
    assert_eq!(last_advance_at, resumed_at);
    restart_advance_clock_on_play_change(
        &mut last_advance_at,
        true,
        true,
        resumed_at + Duration::from_secs(1),
    );
    assert_eq!(last_advance_at, resumed_at);
}
