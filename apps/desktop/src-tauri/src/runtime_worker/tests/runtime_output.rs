//! What the worker sends the UI from the runtime's output: a latched fault over a fresh snapshot,
//! no raw output for a broken one, and the OLED frame already shown in the answer to the UI's start.

use super::super::commands::include_shown_oled_frame;
use super::WorkerTestHost;
use crate::types::encode_runtime_responses;
use playback_runtime::{
    CoreRunner, HostMessage, NativeRunner, NativeRunnerConfig, PlaybackRuntime, RunnerMessage,
    RuntimeConfig, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts, RuntimeOperation,
    RuntimeRecovery, SyncSource,
};
use serde_json::json;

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

    playback.latch_error(
        RuntimeErrorFacts::new(
            RuntimeErrorDomain::Audio,
            RuntimeErrorCode::OperationFailed,
            RuntimeOperation::AudioCommand,
            Some("queue full".into()),
        )
        .with_identity(Some("audio-request".into()), Some(9))
        .into_metadata(RuntimeRecovery::RetainLastGood),
    );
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
                oled: None,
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
    assert_eq!(host.midi_messages.len(), 32);
    assert!(playback.last_good_snapshot().is_none());
}

/// The runtime sent the frame on show before the UI listened, so the answer to the UI's start carries it.
#[test]
fn the_answer_to_the_ui_start_carries_the_oled_frame_already_sent() {
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = WorkerTestHost::default();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_display_time(std::time::Instant::now());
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
    let mut answer = playback
        .ingest_runner_messages_with_output(runner.send(step).unwrap(), &mut host)
        .unwrap()
        .messages;
    assert!(!answer.iter().any(is_frame));

    include_shown_oled_frame(&playback, &mut answer);
    include_shown_oled_frame(&playback, &mut answer);

    assert_eq!(answer.iter().filter(|message| is_frame(message)).count(), 1);
    let values = encode_runtime_responses(answer).unwrap();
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
