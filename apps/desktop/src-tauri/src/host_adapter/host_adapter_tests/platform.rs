use super::recording::block_final_recording_name;
use super::{
    next_event, platform_request, temp_store_dir, test_adapter, test_adapter_with_recording_dir,
};
use crate::host_adapter::AppExit;
use playback_runtime::{
    HostAdapter, HostMessage, RuntimeErrorCode, RuntimeErrorDomain, RuntimeOperation,
    RuntimePlatformEffect, RuntimePlatformRequest, RuntimeSetupPortalErrorCode,
    RuntimeSetupPortalPhase, RuntimeStoreResult, RuntimeUserDataTransferPhase,
};
use rodio_engine_source::EngineEvent;

#[test]
fn sample_list_request_reports_service_unavailable_when_enqueue_fails() {
    let (mut adapter, _) = test_adapter();
    let follow_ups = adapter
        .handle_platform_effect(&platform_request(
            RuntimePlatformEffect::SampleListRequest {
                instrument_slot: 1,
                sample_slot: 2,
                dir: "kits".into(),
            },
        ))
        .unwrap();

    assert!(
        matches!(&follow_ups[..], [HostMessage::RuntimeResult { result: RuntimeStoreResult::Identified { result, .. } }] if matches!(result.as_ref(), RuntimeStoreResult::SampleListError { instrument_slot: 1, sample_slot: 2, dir, message } if dir == "kits" && message == "Desktop platform service unavailable"))
    );
}

#[test]
fn user_data_transfer_close_reports_identified_closed_status() {
    let (mut adapter, _) = test_adapter();
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::UserDataTransferClose,
        "transfer-close-test".into(),
        Some(38),
    );
    let follow_ups = adapter.handle_platform_effect(&request).unwrap();
    assert!(matches!(
        &follow_ups[..],
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, request_id, revision }
        }] if request_id == "transfer-close-test"
            && *revision == Some(38)
            && matches!(result.as_ref(), RuntimeStoreResult::UserDataTransferStatus { status }
                if status.phase == RuntimeUserDataTransferPhase::Closed
                    && status.url.is_none()
                    && status.code.is_none()
                    && status.expires_in_seconds.is_none())
    ));
}

#[test]
fn system_info_request_reports_typed_service_unavailable() {
    let (mut adapter, _) = test_adapter();
    let follow_ups = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::SystemInfoRequest))
        .unwrap();
    assert!(matches!(
        &follow_ups[..],
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, .. }
        }] if matches!(result.as_ref(), RuntimeStoreResult::SystemInfoError { error } if error.code == playback_runtime::RuntimeErrorCode::Unavailable)
    ));
}

#[test]
fn setup_portal_open_remains_a_separate_identified_unsupported_status() {
    let (mut adapter, _) = test_adapter();
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::SetupPortalOpen,
        "setup-portal-test".into(),
        Some(36),
    );
    let follow_ups = adapter.handle_platform_effect(&request).unwrap();
    assert!(matches!(
        &follow_ups[..],
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, request_id, revision }
        }] if request_id == "setup-portal-test"
            && *revision == Some(36)
            && matches!(result.as_ref(), RuntimeStoreResult::SetupPortalStatus { status }
                if status.phase == RuntimeSetupPortalPhase::Unsupported
                    && status.error_code == Some(RuntimeSetupPortalErrorCode::Unsupported)
                    && status.disposition.is_none()
                    && status.portal_suffix.is_none())
    ));
}

#[test]
fn setup_portal_close_has_nothing_to_stop_on_desktop() {
    let (mut adapter, _) = test_adapter();
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::SetupPortalClose,
        "setup-portal-close".into(),
        Some(37),
    );
    assert!(adapter.handle_platform_effect(&request).unwrap().is_empty());
}

#[test]
fn user_data_transfer_open_reports_identified_unsupported_status() {
    let (mut adapter, _) = test_adapter();
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::UserDataTransferOpen,
        "setup-portal-test".into(),
        Some(37),
    );
    let follow_ups = adapter.handle_platform_effect(&request).unwrap();

    let (request_id, revision, result) = match &follow_ups[..] {
        [HostMessage::RuntimeResult {
            result:
                RuntimeStoreResult::Identified {
                    request_id,
                    revision,
                    result,
                },
        }] => (request_id, revision, result.as_ref()),
        _ => panic!("expected one identified setup portal result"),
    };
    assert_eq!(request_id, "setup-portal-test");
    assert_eq!(*revision, Some(37));
    assert_eq!(result.operation(), RuntimeOperation::UserDataTransfer);

    let error = result
        .error_facts()
        .expect("unsupported status has error facts");
    assert_eq!(error.domain, RuntimeErrorDomain::Runtime);
    assert_eq!(error.code, RuntimeErrorCode::Unsupported);
    assert_eq!(error.operation, RuntimeOperation::UserDataTransfer);
    assert!(matches!(
        result,
        RuntimeStoreResult::UserDataTransferStatus { status }
            if status.phase == RuntimeUserDataTransferPhase::Unsupported
                && status.url.is_none()
                && status.code.is_none()
                && status.expires_in_seconds.is_none()
    ));
}

#[test]
fn midi_panic_returns_native_status_result() {
    let (mut adapter, mut rx) = test_adapter();
    let follow_ups = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::MidiPanic))
        .unwrap();
    assert_eq!(
        follow_ups,
        vec![HostMessage::RuntimeResult {
            result: RuntimeStoreResult::MidiStatus {
                ok: true,
                message: Some("Panic sent".into()),
                selected_out_id: None,
                selected_in_id: None,
                port: None,
                answers_pick: false,
            }
        }]
    );
    assert!(matches!(next_event(&mut rx), EngineEvent::AllNotesOff));
}

fn midi_status(
    adapter: &mut crate::host_adapter::DesktopPlaybackHostAdapter,
    effect: RuntimePlatformEffect,
) -> (bool, Option<String>, Option<String>, Option<String>) {
    let follow_ups = adapter
        .handle_platform_effect(&platform_request(effect))
        .unwrap();
    match follow_ups.as_slice() {
        [HostMessage::RuntimeResult {
            result:
                RuntimeStoreResult::MidiStatus {
                    ok,
                    message,
                    selected_out_id,
                    selected_in_id,
                    answers_pick: true,
                    ..
                },
        }] => (
            *ok,
            message.clone(),
            selected_out_id.clone(),
            selected_in_id.clone(),
        ),
        other => panic!("expected one MIDI status, got {other:?}"),
    }
}

#[test]
fn missing_remembered_midi_ports_stay_selected_as_not_connected() {
    let (mut adapter, _) = test_adapter();
    let missing = Some("name:Octessera test port that is never plugged in".to_string());

    let (ok, message, out_id, in_id) = midi_status(
        &mut adapter,
        RuntimePlatformEffect::MidiSelectOutput {
            id: missing.clone(),
        },
    );
    assert!(ok);
    assert_eq!(message.as_deref(), Some("not connected"));
    assert_eq!((out_id, in_id), (missing.clone(), None));

    let (ok, message, out_id, in_id) = midi_status(
        &mut adapter,
        RuntimePlatformEffect::MidiSelectInput {
            id: missing.clone(),
        },
    );
    assert!(ok);
    assert_eq!(message.as_deref(), Some("not connected"));
    assert_eq!((out_id, in_id), (missing.clone(), missing.clone()));

    let (ok, message, out_id, in_id) = midi_status(
        &mut adapter,
        RuntimePlatformEffect::MidiSelectOutput { id: None },
    );
    assert!(ok && message.is_none(), "a pick answers for its own port");
    assert_eq!((out_id, in_id), (None, missing));

    let (ok, message, out_id, in_id) = midi_status(
        &mut adapter,
        RuntimePlatformEffect::MidiSelectInput { id: None },
    );
    assert!(ok && message.is_none());
    assert_eq!((out_id, in_id), (None, None));
}

#[test]
fn desktop_update_apply_returns_typed_unsupported() {
    let (mut adapter, _) = test_adapter();
    let follow_ups = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::UpdateApply))
        .unwrap();

    assert!(matches!(
        &follow_ups[..],
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::RuntimeFailure { error }
        }] if error.code == playback_runtime::RuntimeErrorCode::Unsupported
    ));
}

/// The desktop refuses a USB SD2 transfer as the Pi refuses one it cannot start, silencing
/// nothing, so a sample preview and its mark play on.
#[test]
fn usb_sd2_transfer_is_refused_as_unsupported() {
    let (mut adapter, _) = test_adapter();
    for effect in [
        RuntimePlatformEffect::UsbSdTransferStart,
        RuntimePlatformEffect::UsbSdTransferStop,
    ] {
        let follow_ups = adapter
            .handle_platform_effect(&platform_request(effect))
            .unwrap();
        assert!(
            matches!(
                &follow_ups[..],
                [HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::RuntimeFailure { error }
                }] if error.code == RuntimeErrorCode::Unsupported
                    && error.message.as_deref() == Some("USB SD2 transfer is Pi-only")
            ),
            "{follow_ups:?}"
        );
    }
}

#[test]
fn power_effects_request_quit_or_relaunch() {
    for (effect, expected) in [
        (RuntimePlatformEffect::Shutdown, AppExit::Quit),
        (RuntimePlatformEffect::Reboot, AppExit::Relaunch),
        (RuntimePlatformEffect::RestartApp, AppExit::Relaunch),
    ] {
        let (mut adapter, _) = test_adapter();
        let follow_ups = adapter
            .handle_platform_effect(&platform_request(effect.clone()))
            .unwrap();
        assert!(follow_ups.is_empty());
        assert_eq!(
            adapter.take_app_exit(),
            Some((expected, std::time::Duration::from_millis(150)))
        );
        assert_eq!(adapter.take_app_exit(), None);

        let directory = temp_store_dir("power-unfinished-take");
        let (mut adapter, _) = test_adapter_with_recording_dir(directory.clone());
        adapter
            .handle_platform_effect(&platform_request(
                RuntimePlatformEffect::RecordingStartAudio { max_minutes: 1 },
            ))
            .unwrap();
        block_final_recording_name(&directory);
        let shown = adapter
            .handle_platform_effect(&platform_request(effect))
            .unwrap();
        assert!(
            matches!(&shown[..], [HostMessage::RuntimeResult {
                result: RuntimeStoreResult::RuntimeFailure { error }
            }] if error.operation == RuntimeOperation::Recording
                && error.message.as_deref().unwrap().starts_with("recording left unfinished: ")),
            "{shown:?}"
        );
        assert_eq!(
            adapter.take_app_exit(),
            Some((expected, playback_runtime::RECORDING_LEFT_POPUP))
        );
        let _ = std::fs::remove_dir_all(directory);
    }
}
