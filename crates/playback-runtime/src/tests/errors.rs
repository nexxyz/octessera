use super::support::{canonical_oled_snapshot, set_runtime_playing, FakeHost, FakeRunner};
use crate::{
    HostMessage, PlaybackRuntime, RunnerMessage, RuntimeConfig, RuntimeErrorCode,
    RuntimeErrorDomain, RuntimeErrorFacts, RuntimeErrorMetadata, RuntimeOperation, RuntimeRecovery,
    RuntimeStatus, RuntimeStatusState, RuntimeStoreResult, RuntimeTransportState, SyncSource,
};
use serde_json::json;

#[test]
fn panic_clears_pending_notes_and_sends_all_notes_off() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: u16::MAX,
        midi_echo_guard: true,
    });
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();

    runtime.advance(500, &mut runner, &mut host).unwrap();
    host.midi_messages.clear();

    runtime.panic(&mut host).unwrap();

    let expected = (0..16_u8)
        .flat_map(|channel| [vec![0xB0 | channel, 120, 0], vec![0xB0 | channel, 123, 0]])
        .collect::<Vec<_>>();
    assert_eq!(host.midi_messages, expected);
    assert_eq!(host.silence_calls, 0);
}

#[test]
fn runtime_errors_decorate_presentations_and_preserve_last_good_state() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut good_snapshot = canonical_oled_snapshot("good");
    good_snapshot["transport"] = json!({ "tick": 1 });
    let mut later_snapshot = canonical_oled_snapshot("later");
    later_snapshot["transport"] = json!({ "tick": 2 });
    let good_status = RuntimeStatus {
        state: RuntimeStatusState::Running,
        transport: RuntimeTransportState::Playing,
        current_ppqn_pulse: 24,
        pending_resync: false,
        sync_source: SyncSource::Internal,
        message: None,
        error: None,
    };

    runtime
        .ingest_runner_messages(
            vec![
                RunnerMessage::Snapshot {
                    snapshot: good_snapshot.clone(),
                },
                RunnerMessage::RuntimeStatus {
                    status: good_status.clone(),
                },
            ],
            &mut host,
        )
        .unwrap();

    let error = RuntimeErrorFacts::new(
        RuntimeErrorDomain::Storage,
        RuntimeErrorCode::OperationFailed,
        RuntimeOperation::StoreLoadDefault,
        Some("disk full".into()),
    )
    .with_identity(Some("load-default-1".into()), Some(4))
    .into_metadata(RuntimeRecovery::RetainLastGood);
    runtime
        .ingest_runner_messages(
            vec![RunnerMessage::RuntimeStatus {
                status: RuntimeStatus {
                    state: RuntimeStatusState::Error,
                    transport: RuntimeTransportState::Playing,
                    current_ppqn_pulse: 24,
                    pending_resync: false,
                    sync_source: SyncSource::Internal,
                    message: Some("disk full".into()),
                    error: Some(error.clone()),
                },
            }],
            &mut host,
        )
        .unwrap();

    assert_eq!(runtime.last_good_snapshot(), Some(&good_snapshot));
    assert_eq!(runtime.last_good_status(), Some(&good_status));
    assert_eq!(
        runtime.last_status().unwrap().state,
        RuntimeStatusState::Error
    );
    assert_eq!(runtime.last_status().unwrap().error, Some(error.clone()));
    assert!(runtime.last_snapshot().is_some_and(|snapshot| {
        snapshot["transport"]["tick"] == 1
            && snapshot["runtimeError"] == serde_json::to_value(&error).unwrap()
            && snapshot["oledFrameRevision"]
                .as_u64()
                .is_some_and(|revision| revision > 0)
    }));

    runtime
        .ingest_runner_messages(
            vec![
                RunnerMessage::Snapshot {
                    snapshot: later_snapshot.clone(),
                },
                RunnerMessage::RuntimeStatus {
                    status: good_status,
                },
            ],
            &mut host,
        )
        .unwrap();
    assert_eq!(runtime.last_good_snapshot(), Some(&later_snapshot));
    assert!(runtime.last_snapshot().is_some_and(|snapshot| {
        snapshot["transport"]["tick"] == 2
            && snapshot["runtimeError"] == serde_json::to_value(&error).unwrap()
            && snapshot["oledFrameRevision"]
                .as_u64()
                .is_some_and(|revision| revision > 0)
    }));

    runtime.ingest_runtime_result(&RuntimeStoreResult::OperationSucceeded {
        operation: RuntimeOperation::StoreLoadDefault,
        request_id: Some("load-default-1".into()),
        revision: Some(4),
    });
    assert!(runtime.latched_errors().is_empty());
    assert_eq!(
        runtime.last_status().unwrap().state,
        RuntimeStatusState::Running
    );
    assert!(runtime.last_snapshot().is_some_and(|snapshot| {
        snapshot["transport"]["tick"] == 2
            && snapshot.get("runtimeError").is_none()
            && snapshot["oledFrameRevision"]
                .as_u64()
                .is_some_and(|revision| revision > 0)
    }));

    runtime.ingest_runtime_result(&RuntimeStoreResult::SampleListError {
        instrument_slot: 0,
        sample_slot: 0,
        dir: "samples".into(),
        message: "permission denied".into(),
    });
    assert_eq!(
        runtime.latched_errors()[0].facts.operation,
        RuntimeOperation::SampleList
    );
    runtime.ingest_runtime_result(&RuntimeStoreResult::SampleListResult {
        instrument_slot: 0,
        sample_slot: 0,
        dir: "samples".into(),
        entries: Vec::new(),
    });
    assert!(runtime.latched_errors().is_empty());
}

#[test]
fn status_only_runtime_error_still_publishes_the_error_snapshot() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    runtime
        .ingest_runner_messages_with_output(
            vec![RunnerMessage::Snapshot {
                snapshot: canonical_oled_snapshot("normal"),
            }],
            &mut host,
        )
        .unwrap();
    let error = RuntimeErrorMetadata::operation_failed(
        RuntimeErrorDomain::Storage,
        RuntimeOperation::StoreLoadDefault,
        RuntimeRecovery::RetainLastGood,
        "disk full".into(),
    );
    let output = runtime
        .ingest_runner_messages_with_output(
            vec![RunnerMessage::RuntimeStatus {
                status: RuntimeStatus {
                    state: RuntimeStatusState::Error,
                    transport: RuntimeTransportState::Stopped,
                    current_ppqn_pulse: 0,
                    pending_resync: false,
                    sync_source: SyncSource::Internal,
                    message: None,
                    error: Some(error.clone()),
                },
            }],
            &mut host,
        )
        .unwrap();
    assert!(output.messages.iter().any(|message| matches!(message,
        RunnerMessage::Snapshot { snapshot } if snapshot["runtimeError"] == serde_json::to_value(&error).unwrap()
    )));
    assert!(
        matches!(output.messages.last(), Some(RunnerMessage::RuntimeStatus { status }) if status.error.as_ref() == Some(&error))
    );
}

#[test]
fn stop_and_silence_stops_runner_and_panics_all_routes() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);
    host.midi_messages.clear();

    runtime
        .recover_from_error(
            RuntimeErrorMetadata::operation_failed(
                RuntimeErrorDomain::Runtime,
                RuntimeOperation::RuntimeDispatch,
                RuntimeRecovery::StopAndSilence,
                "runner failed".into(),
            ),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert!(matches!(
        runner.seen.last(),
        Some(HostMessage::TransportStop)
    ));
    assert_eq!(host.midi_messages.len(), 33);
    assert_eq!(host.silence_calls, 1);
    assert_eq!(
        runtime.last_status().unwrap().transport,
        RuntimeTransportState::Stopped
    );
    assert_eq!(
        runtime.last_status().unwrap().state,
        RuntimeStatusState::Error
    );
}

#[test]
fn safety_operation_continues_to_external_midi_when_internal_silence_fails() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = FakeRunner::default();
    let mut host = FakeHost {
        fail_internal_silence: true,
        ..FakeHost::default()
    };
    set_runtime_playing(&mut runtime, &mut host);
    host.midi_messages.clear();

    runtime
        .recover_from_error(
            RuntimeErrorMetadata::operation_failed(
                RuntimeErrorDomain::Runtime,
                RuntimeOperation::RuntimeDispatch,
                RuntimeRecovery::StopAndSilence,
                "runner failed".into(),
            ),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert!(runner
        .seen
        .iter()
        .any(|message| matches!(message, HostMessage::TransportStop)));
    assert_eq!(host.silence_calls, 1);
    assert_eq!(host.midi_messages.len(), 33);
    assert!(runtime
        .latched_errors()
        .iter()
        .any(|error| error.facts.domain == RuntimeErrorDomain::Audio));
}

#[test]
fn malformed_snapshot_is_typed_safe_and_requests_stop_without_panicking() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    runtime
        .ingest_runner_messages(
            vec![RunnerMessage::Snapshot {
                snapshot: json!({ "trusted": true }),
            }],
            &mut host,
        )
        .unwrap();
    host.midi_messages.clear();

    let output = runtime
        .ingest_runner_messages_with_output(
            vec![RunnerMessage::Snapshot {
                snapshot: json!(42),
            }],
            &mut host,
        )
        .unwrap();

    assert_eq!(
        runtime.last_good_snapshot(),
        Some(&json!({ "trusted": true }))
    );
    assert_eq!(
        runtime.latched_errors()[0].facts.operation,
        RuntimeOperation::Snapshot
    );
    assert_eq!(
        runtime.latched_errors()[0].facts.domain,
        RuntimeErrorDomain::Serialization
    );
    assert_eq!(host.midi_messages.len(), 32);
    assert!(output
        .follow_ups
        .iter()
        .any(|message| matches!(message, HostMessage::TransportStop)));
}

#[test]
fn fault_clear_requires_matching_request_and_revision_identity() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let make_error = |revision| {
        RuntimeErrorFacts::new(
            RuntimeErrorDomain::Audio,
            RuntimeErrorCode::OperationFailed,
            RuntimeOperation::AudioCommand,
            Some("audio queue failed".into()),
        )
        .with_identity(Some("audio-request".into()), Some(revision))
        .into_metadata(RuntimeRecovery::RetainLastGood)
    };

    runtime.latch_error(make_error(1));
    runtime.latch_error(make_error(2));
    runtime.clear_error_with_identity(
        RuntimeOperation::AudioCommand,
        Some("audio-request"),
        Some(1),
    );

    assert_eq!(runtime.latched_errors().len(), 1);
    assert_eq!(runtime.latched_errors()[0].facts.revision, Some(2));
    runtime.ingest_runtime_result(&RuntimeStoreResult::OperationSucceeded {
        operation: RuntimeOperation::AudioCommand,
        request_id: Some("audio-request".into()),
        revision: Some(2),
    });
    assert!(runtime.latched_errors().is_empty());
}

#[test]
fn identified_audio_prep_failure_retains_last_good_snapshot() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    let snapshot = json!({ "audio": { "revision": 3 } });
    runtime
        .ingest_runner_messages(
            vec![RunnerMessage::Snapshot {
                snapshot: snapshot.clone(),
            }],
            &mut host,
        )
        .unwrap();

    runtime.ingest_runtime_result(&RuntimeStoreResult::Identified {
        result: Box::new(RuntimeStoreResult::RuntimeFailure {
            error: RuntimeErrorFacts::new(
                RuntimeErrorDomain::Audio,
                RuntimeErrorCode::InvalidPayload,
                RuntimeOperation::AudioCommand,
                Some("sample decode failed".into()),
            ),
        }),
        request_id: "audio-3".into(),
        revision: Some(3),
    });

    assert_eq!(runtime.last_good_snapshot(), Some(&snapshot));
    assert_eq!(
        runtime.latched_errors()[0].facts.operation,
        RuntimeOperation::AudioCommand
    );
    assert_eq!(
        runtime.latched_errors()[0].facts.code,
        RuntimeErrorCode::InvalidPayload
    );
    assert_eq!(
        runtime.latched_errors()[0].recovery,
        RuntimeRecovery::RetainLastGood
    );
}

#[test]
fn worker_emission_and_persistence_faults_do_not_safety_stop() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = FakeRunner::default();
    let mut host = FakeHost::default();

    runtime
        .recover_from_facts(
            RuntimeErrorFacts::new(
                RuntimeErrorDomain::Runtime,
                RuntimeErrorCode::OperationFailed,
                RuntimeOperation::RuntimeEmission,
                Some("emit failed".into()),
            ),
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert!(runner.seen.is_empty());
    assert_eq!(
        runtime.latched_errors()[0].recovery,
        RuntimeRecovery::RetainLastGood
    );

    runtime.clear_error(RuntimeOperation::RuntimeEmission);
    runtime
        .recover_from_facts(
            RuntimeErrorFacts::new(
                RuntimeErrorDomain::Storage,
                RuntimeErrorCode::OperationFailed,
                RuntimeOperation::Persistence,
                Some("save failed".into()),
            ),
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert!(runner.seen.is_empty());
    assert_eq!(runtime.latched_errors()[0].recovery, RuntimeRecovery::Retry);
}

#[test]
fn matching_emission_and_persistence_successes_clear_recovery_faults() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());

    runtime.latch_error(RuntimeErrorMetadata::operation_failed(
        RuntimeErrorDomain::Runtime,
        RuntimeOperation::RuntimeEmission,
        RuntimeRecovery::RetainLastGood,
        "emit failed".into(),
    ));
    runtime.ingest_runtime_result(&RuntimeStoreResult::OperationSucceeded {
        operation: RuntimeOperation::RuntimeEmission,
        request_id: None,
        revision: None,
    });
    assert!(runtime.latched_errors().is_empty());

    runtime.latch_error(RuntimeErrorMetadata::operation_failed(
        RuntimeErrorDomain::Storage,
        RuntimeOperation::Persistence,
        RuntimeRecovery::Retry,
        "save failed".into(),
    ));
    runtime.ingest_runtime_result(&RuntimeStoreResult::Identified {
        result: Box::new(RuntimeStoreResult::SaveRecoveryResult { ok: true }),
        request_id: "recovery-1".into(),
        revision: Some(7),
    });
    assert!(runtime.latched_errors().is_empty());
}

#[test]
fn a_failed_update_status_shows_its_own_message_and_latches_no_error_screen() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let result = RuntimeStoreResult::DeviceUpdateStatus {
        ok: false,
        message: "health validation failed".into(),
    };

    runtime.ingest_runtime_result(&result);

    assert!(runtime.latched_errors().is_empty());
}

#[test]
fn a_failed_recording_status_does_not_clear_a_latched_recording_error() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    runtime.latch_error(RuntimeErrorMetadata::operation_failed(
        RuntimeErrorDomain::Recording,
        RuntimeOperation::Recording,
        RuntimeRecovery::RetainLastGood,
        "writer failed".into(),
    ));

    runtime.ingest_runtime_result(&RuntimeStoreResult::RecordingStatus {
        ok: false,
        message: "Recording incomplete".into(),
        active: false,
    });

    assert_eq!(runtime.latched_errors().len(), 1);
}
