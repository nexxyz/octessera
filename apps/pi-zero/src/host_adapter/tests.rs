use super::*;
use crate::usb_config::UsbAudioOut;
use playback_runtime::{
    AudioOutputSet, HostMessage, RuntimeErrorCode, RuntimeErrorDomain, RuntimePlatformEffect,
    RuntimePlatformRequest, RuntimeSetupPortalPhase, RuntimeStoreResult,
};
use std::time::{Duration, Instant};

fn assert_sd2_store_error(response: &[HostMessage], message: &str) {
    let [HostMessage::RuntimeResult {
        result: RuntimeStoreResult::RuntimeFailure { error },
    }] = response
    else {
        panic!("expected one SD2 gate failure");
    };
    assert_eq!(error.message.as_deref(), Some(message));
    assert_eq!(error.code, RuntimeErrorCode::Unavailable);
}

#[test]
fn raspberry_drum_hit_goes_to_audio_fifo_and_rejects_invalid_fields() {
    let root = std::env::temp_dir().join(format!("octessera-pi-drum-host-{}", std::process::id()));
    let (audio, _, mut rx, _) =
        crate::audio::test_service_with_recording_dir(root.join("recordings"));
    let mut adapter = PiHostAdapter::new(
        Some(audio),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
    );
    let hit = TileHit {
        instrument_slot: 1,
        voice: 7,
        tile: 0,
        pitch_cents: -2400,
        velocity: 100,
        midi_note: 36,
    };
    adapter.handle_runtime_tile_hit(&hit, None).unwrap();
    assert!(matches!(
        rx.try_recv(),
        Ok(EngineEvent::TileHit {
            instrument_slot: 1,
            voice: 7,
            tile: 0,
            pitch_cents: -2400,
            velocity: 100,
            ..
        })
    ));
    for invalid in [
        TileHit {
            instrument_slot: 8,
            ..hit.clone()
        },
        TileHit {
            voice: 8,
            ..hit.clone()
        },
        TileHit {
            pitch_cents: 4801,
            ..hit.clone()
        },
        TileHit {
            velocity: 128,
            ..hit
        },
    ] {
        assert_eq!(
            adapter
                .handle_runtime_tile_hit(&invalid, None)
                .unwrap_err()
                .facts
                .code,
            RuntimeErrorCode::InvalidPayload
        );
    }
    assert!(rx.try_recv().is_err());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn raspberry_sd2_start_rejects_active_usb_audio() {
    let root =
        std::env::temp_dir().join(format!("octessera-pi-sd2-usb-audio-{}", std::process::id()));
    let mut adapter = PiHostAdapter::new(
        None,
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        AudioOutputSet::from_flags(false, true, false).unwrap(),
    );
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::UsbSdTransferStart,
        "sd2-usb-audio".into(),
        None,
    );
    let response = adapter.handle_platform_effect(&request).unwrap();
    assert_sd2_store_error(
        &response,
        "USB SD2 transfer blocked while USB audio out is active",
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn raspberry_sd2_start_rejects_enabled_usb_midi() {
    let root =
        std::env::temp_dir().join(format!("octessera-pi-sd2-usb-midi-{}", std::process::id()));
    let mut adapter = PiHostAdapter::new(
        None,
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        true,
        UsbAudioOut::Jack,
    );
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::UsbSdTransferStart,
        "sd2-usb-midi".into(),
        None,
    );
    let response = adapter.handle_platform_effect(&request).unwrap();
    assert_sd2_store_error(
        &response,
        "USB SD2 transfer blocked while USB MIDI out is enabled",
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn raspberry_sd2_start_rejects_active_recording() {
    let root =
        std::env::temp_dir().join(format!("octessera-pi-sd2-recording-{}", std::process::id()));
    let audio = crate::audio::test_service_with_prep_worker();
    audio.start_recording(1).unwrap();
    let mut adapter = PiHostAdapter::new(
        Some(audio.clone()),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
    );
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::UsbSdTransferStart,
        "sd2-recording".into(),
        None,
    );
    let response = adapter.handle_platform_effect(&request).unwrap();
    assert_sd2_store_error(
        &response,
        "USB SD2 transfer blocked while recording is active",
    );
    assert!(audio.is_recording().unwrap());
    audio.stop_recording().unwrap();
    let _ = std::fs::remove_dir_all(root);
}

/// A recording state the gate cannot read refuses the start before anything is silenced, as the
/// other gates do, so a sample preview's mark plays on.
#[test]
fn raspberry_sd2_start_refuses_an_unreadable_recording_state() {
    let root =
        std::env::temp_dir().join(format!("octessera-pi-sd2-poisoned-{}", std::process::id()));
    let audio = crate::audio::test_service_with_prep_worker();
    audio.poison_recorder_for_test();
    let mut adapter = PiHostAdapter::new(
        Some(audio),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
    );
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::UsbSdTransferStart,
        "sd2-poisoned".into(),
        None,
    );
    let response = adapter.handle_platform_effect(&request).unwrap();
    assert_sd2_store_error(&response, "recorder lock poisoned");
    let _ = std::fs::remove_dir_all(root);
}

/// A start that passes the gates silences the audio before it queues its job, so a full queue
/// answers as the job's own failure does, an operation failure, not as a gate's refusal.
#[test]
fn raspberry_sd2_start_answers_a_full_queue_as_a_failed_transfer() {
    let root = std::env::temp_dir().join(format!("octessera-pi-sd2-queue-{}", std::process::id()));
    let mut adapter = PiHostAdapter::new(
        None,
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
    );
    let service = &adapter.core.platform_service;
    let (entered_tx, entered_rx) = std::sync::mpsc::sync_channel(1);
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let gate = crate::platform_service::PlatformJobKind::TestGate {
        entered: entered_tx,
        release: release_rx,
    };
    let info = |id: String| {
        RuntimePlatformRequest::new(RuntimePlatformEffect::SystemInfoRequest, id, None)
    };
    let job = crate::platform_service::PlatformJob::new;
    service.enqueue(job(info("gate".into()), gate)).unwrap();
    entered_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    for index in 0..32 {
        let fill = job(
            info(format!("fill-{index}")),
            crate::platform_service::PlatformJobKind::SystemInfo,
        );
        service.enqueue(fill).unwrap();
    }
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::UsbSdTransferStart,
        "sd2-queue".into(),
        None,
    );
    let response = adapter.handle_platform_effect(&request).unwrap();
    release_tx.send(()).unwrap();
    assert!(
        matches!(
            response.as_slice(),
            [HostMessage::RuntimeResult {
                result: RuntimeStoreResult::RuntimeFailure { error }
            }] if error.code == RuntimeErrorCode::OperationFailed
                && error.request_id.as_deref() == Some("sd2-queue")
                && error.message.as_deref().is_some_and(|message| message.contains("queue is full"))
        ),
        "{response:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn raspberry_audio_oled_effect_starts_and_rejects_another_mode() {
    let root = std::env::temp_dir().join(format!("octessera-pi-audio-oled-{}", std::process::id()));
    let audio = crate::audio::test_service_with_prep_worker();
    let mut adapter = PiHostAdapter::new(
        Some(audio.clone()),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
    );
    let oled = RuntimePlatformRequest::new(
        RuntimePlatformEffect::RecordingStartAudioOled { max_minutes: 1 },
        "audio-oled-start".into(),
        None,
    );
    let started = adapter.handle_platform_effect(&oled).unwrap();
    assert!(matches!(
        started.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::RecordingStatus {
                ok: true,
                message,
                active: true,
            }
        }] if message == "Recording started"
    ));
    let active = adapter
        .handle_platform_effect(&RuntimePlatformRequest::new(
            RuntimePlatformEffect::RecordingStartAudio { max_minutes: 1 },
            "audio-start".into(),
            None,
        ))
        .unwrap();
    assert!(matches!(
        active.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::RecordingStatus {
                ok: true,
                message,
                active: true,
            }
        }] if message == "Recording is already running"
    ));
    let response = adapter
        .handle_platform_effect(&RuntimePlatformRequest::new(
            RuntimePlatformEffect::RecordingStop,
            "audio-oled-stop".into(),
            None,
        ))
        .unwrap();
    assert!(response.is_empty());
    assert!(matches!(
        adapter.await_recording_status(),
        RuntimeStoreResult::RecordingStatus {
            ok: true,
            message,
            active: false,
        } if message == "Recording saved"
    ));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn raspberry_recording_stop_failure_preserves_error_detail() {
    let root = std::env::temp_dir().join(format!(
        "octessera-pi-recording-stop-error-{}",
        std::process::id()
    ));
    let recordings = root.join("recordings");
    std::fs::create_dir_all(&recordings).unwrap();
    let (audio, _, _, _) = crate::audio::test_service_with_recording_dir(recordings.clone());
    audio.start_recording(1).unwrap();
    let partial = std::fs::read_dir(&recordings)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().ends_with(".partial.wav"))
        .expect("partial WAV");
    let stem = partial
        .file_name()
        .unwrap()
        .to_string_lossy()
        .trim_end_matches(".partial.wav")
        .to_string();
    std::fs::create_dir(recordings.join(format!("{stem}.wav"))).unwrap();
    let mut adapter = PiHostAdapter::new(
        Some(audio.clone()),
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
    );

    assert!(adapter
        .handle_platform_effect(&RuntimePlatformRequest::new(
            RuntimePlatformEffect::RecordingStop,
            "recording-stop-error".into(),
            None,
        ))
        .unwrap()
        .is_empty());
    let RuntimeStoreResult::RuntimeFailure { error } = adapter.await_recording_status() else {
        panic!("expected a recording failure");
    };
    assert_eq!(error.domain, RuntimeErrorDomain::Recording);
    assert_eq!(error.code, RuntimeErrorCode::OperationFailed);
    assert!(error
        .message
        .as_deref()
        .is_some_and(|message| message.contains("already exists")));
    assert!(!audio.is_recording().unwrap());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn preset_patch_path_rejects_unsafe_names() {
    let store_dir = PathBuf::from("store");
    let _adapter = PiHostAdapter::new(
        None,
        PathBuf::from("store"),
        PathBuf::from("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
    );
    assert!(crate::platform_service::preset_patch_path(&store_dir, "safe").is_ok());
    for name in ["bad/name", r"bad\name", r"C:\x", "CON", "bad:name"] {
        assert!(
            crate::platform_service::preset_patch_path(&store_dir, name).is_err(),
            "{name:?}"
        );
    }
}

#[test]
fn raspberry_power_request_requires_recovery_save_before_acceptance() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-power");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(root.join("store")).unwrap();
    std::fs::create_dir_all(root.join("samples")).unwrap();
    let full: serde_json::Value =
        serde_json::from_str(include_str!("../../../../config/generated/pi/default.json")).unwrap();
    let documents = crate::pi_store_test_support::write_pair(&root.join("store"), &full);
    for (effect, power_request) in [
        (RuntimePlatformEffect::Reboot, PowerRequest::Reboot),
        (RuntimePlatformEffect::RestartApp, PowerRequest::RestartApp),
    ] {
        let mut adapter = PiHostAdapter::new(
            None,
            root.join("store"),
            root.join("samples"),
            Arc::new(|_| {}),
            false,
            UsbAudioOut::Jack,
        );
        let power = RuntimePlatformRequest::new(effect, "power".into(), None);
        assert!(!adapter.handle_platform_effect(&power).unwrap().is_empty());
        assert!(adapter.take_power_request().is_none());

        let recovery = RuntimePlatformRequest::new(
            RuntimePlatformEffect::StoreSaveRecovery {
                payload: documents.patch.clone(),
            },
            "recovery".into(),
            None,
        );
        assert_eq!(adapter.handle_platform_effect(&recovery).unwrap().len(), 1);
        assert!(adapter.handle_platform_effect(&power).unwrap().is_empty());
        assert!(!adapter.handle_platform_effect(&power).unwrap().is_empty());
        assert_eq!(adapter.take_power_request(), Some(power_request));
        assert_eq!(adapter.save_recovery_for_power(), Ok(()));
    }
    let _ = std::fs::remove_dir_all(root);
}

#[cfg(any(unix, windows))]
#[test]
fn raspberry_adapter_supports_setup_portal_effect() {
    #[cfg(unix)]
    // SAFETY: geteuid has no preconditions and cannot fail.
    if unsafe { libc::geteuid() } != 0 {
        return;
    }
    use crate::setup_portal::SetupPortalEnvironment;
    use crate::setup_portal_files::SetupPortalPaths;
    use playback_runtime::{RuntimePlatformEffect, RuntimePlatformRequest, RuntimeStoreResult};
    use std::fs;
    use std::sync::Arc;
    let root = crate::test_temp_dir::unique_temp_path("octessera-pi-setup-adapter");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let public = root.join("public");
    let paths = SetupPortalPaths {
        request: root.join("request").join("inbox").join("start"),
        current: public.join("current.json"),
        public,
    };
    fs::create_dir_all(paths.request.parent().unwrap()).unwrap();
    fs::create_dir_all(&paths.public).unwrap();
    fs::set_permissions(paths.request.parent().unwrap(), permissions(0o700)).unwrap();
    fs::set_permissions(&paths.public, permissions(0o750)).unwrap();
    let environment = SetupPortalEnvironment::test(paths.clone(), 0);
    let mut adapter = PiHostAdapter::new_with_setup_environment(
        None,
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        UsbAudioOut::Jack,
        environment,
    );
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::SetupPortalOpen,
        "pi-setup".into(),
        Some(2),
    );
    let started = adapter.handle_platform_effect(&request).unwrap();
    let HostMessage::RuntimeResult {
        result:
            RuntimeStoreResult::Identified {
                result,
                request_id,
                revision,
            },
    } = &started[0]
    else {
        panic!("starting setup portal status");
    };
    assert_eq!(request_id, "pi-setup");
    assert_eq!(*revision, Some(2));
    let RuntimeStoreResult::SetupPortalStatus { status } = result.as_ref() else {
        panic!("starting setup portal result");
    };
    assert_eq!(status.phase, RuntimeSetupPortalPhase::Starting);
    assert_eq!(fs::read(&paths.request).unwrap(), b"start\n");
    fs::remove_file(&paths.request).unwrap();
    let publish = |status: serde_json::Value| {
        let staged = paths.public.join(".current.json.tmp");
        fs::write(&staged, serde_json::to_vec(&status).unwrap()).unwrap();
        fs::set_permissions(&staged, permissions(0o640)).unwrap();
        fs::rename(&staged, &paths.current).unwrap();
    };
    publish(
        serde_json::json!({"schema":1,"status":{"type":"setup_portal_status","phase":"starting","disposition":"accepted","rebootRequired":false}}),
    );
    wait_for_setup_portal_phase(&adapter, RuntimeSetupPortalPhase::Starting, None);
    publish(
        serde_json::json!({"schema":1,"status":{"type":"setup_portal_status","phase":"portal_ready","portalSuffix":"abcd","rebootRequired":false}}),
    );
    wait_for_setup_portal_phase(&adapter, RuntimeSetupPortalPhase::PortalReady, Some("abcd"));
    let _ = fs::remove_dir_all(root);
}

fn wait_for_setup_portal_phase(
    adapter: &PiHostAdapter,
    expected_phase: RuntimeSetupPortalPhase,
    expected_suffix: Option<&str>,
) {
    let timeout = Duration::from_secs(5);
    let deadline = Instant::now() + timeout;
    let mut responses = Vec::new();
    let mut found = false;
    while Instant::now() < deadline {
        for message in adapter.drain_platform_results(4) {
            if let HostMessage::RuntimeResult {
                result:
                    RuntimeStoreResult::Identified {
                        request_id,
                        revision: Some(2),
                        result,
                    },
            } = &message
            {
                if request_id == "pi-setup" {
                    match result.as_ref() {
                        RuntimeStoreResult::RuntimeFailure { .. }
                        | RuntimeStoreResult::StoreError { .. } => {
                            panic!("pi-setup revision 2 failed: {result:?}");
                        }
                        RuntimeStoreResult::SetupPortalStatus { status }
                            if matches!(
                                &status.phase,
                                RuntimeSetupPortalPhase::Failed
                                    | RuntimeSetupPortalPhase::TimedOut
                                    | RuntimeSetupPortalPhase::Unsupported
                            ) =>
                        {
                            panic!("pi-setup revision 2 failed: {status:?}");
                        }
                        RuntimeStoreResult::SetupPortalStatus { status }
                            if status.phase == expected_phase
                                && status.portal_suffix.as_deref() == expected_suffix =>
                        {
                            found = true;
                        }
                        _ => {}
                    }
                }
            }
            responses.push(message);
            if found {
                break;
            }
        }
        if found {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        found,
        "timed out after {timeout:?} waiting for pi-setup revision 2 {expected_phase:?} status; drained responses: {responses:?}"
    );
}

#[cfg(any(unix, windows))]
fn permissions(mode: u32) -> std::fs::Permissions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::Permissions::from_mode(mode)
    }
    #[cfg(windows)]
    {
        let _ = mode;
        std::fs::metadata(".").unwrap().permissions()
    }
}
