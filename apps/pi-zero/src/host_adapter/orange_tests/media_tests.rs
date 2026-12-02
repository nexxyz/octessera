use super::*;
use crate::audio::{test_service, test_service_with_outputs, test_service_with_recording_dir};
use playback_runtime::{AudioOutputSet, RuntimeErrorCode, RuntimeErrorDomain};

mod seed_tests;

fn assert_sd2_start_rejected(response: &[HostMessage], message: &str) {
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
fn orange_sd2_start_rejects_active_usb_audio() {
    let (store, samples) = directories();
    let audio = test_service_with_outputs(AudioOutputSet::from_flags(false, true, false).unwrap());
    let mut adapter = PiHostAdapter::with_directories(
        audio,
        store.clone(),
        samples.clone(),
        Arc::new(|_| {}),
        false,
    )
    .unwrap();

    let response = adapter
        .handle_platform_effect(&request(
            RuntimePlatformEffect::UsbSdTransferStart,
            "sd2-usb-audio",
        ))
        .unwrap();
    assert_sd2_start_rejected(
        &response,
        "USB SD2 transfer blocked while USB audio out is active",
    );
    let _ = std::fs::remove_dir_all(store.parent().unwrap());
    let _ = std::fs::remove_dir_all(samples);
}

#[test]
fn orange_sd2_start_rejects_enabled_usb_midi() {
    let (audio, _, _) = test_service();
    let (store, samples) = directories();
    let mut adapter = PiHostAdapter::with_directories(
        audio,
        store.clone(),
        samples.clone(),
        Arc::new(|_| {}),
        true,
    )
    .unwrap();

    let response = adapter
        .handle_platform_effect(&request(
            RuntimePlatformEffect::UsbSdTransferStart,
            "sd2-usb-midi",
        ))
        .unwrap();
    assert_sd2_start_rejected(
        &response,
        "USB SD2 transfer blocked while USB MIDI out is enabled",
    );
    let _ = std::fs::remove_dir_all(store.parent().unwrap());
    let _ = std::fs::remove_dir_all(samples);
}

#[test]
fn orange_sd2_start_rejects_active_recording() {
    let (store, samples) = directories();
    let recordings = store.parent().unwrap().join("recordings");
    let (audio, _, _, _) = test_service_with_recording_dir(recordings);
    audio.start_recording(1).unwrap();
    let mut adapter = PiHostAdapter::with_directories(
        audio.clone(),
        store.clone(),
        samples.clone(),
        Arc::new(|_| {}),
        false,
    )
    .unwrap();

    let response = adapter
        .handle_platform_effect(&request(
            RuntimePlatformEffect::UsbSdTransferStart,
            "sd2-recording",
        ))
        .unwrap();
    assert_sd2_start_rejected(
        &response,
        "USB SD2 transfer blocked while recording is active",
    );
    assert!(audio.is_recording().unwrap());
    audio.stop_recording().unwrap();
    let _ = std::fs::remove_dir_all(store.parent().unwrap());
    let _ = std::fs::remove_dir_all(samples);
}

#[test]
fn orange_recording_effect_writes_internal_stereo_wav_and_stops_cleanly() {
    let (store, samples) = directories();
    let recordings = store.parent().unwrap().join("recordings");
    let (audio, _, _, _) = test_service_with_recording_dir(recordings.clone());
    let mut adapter = PiHostAdapter::with_directories(
        audio.clone(),
        store.clone(),
        samples.clone(),
        Arc::new(|_| {}),
        false,
    )
    .unwrap();

    assert!(matches!(
        adapter
        .handle_platform_effect(&request(
            RuntimePlatformEffect::RecordingStartAudio {
                max_minutes: u16::MAX,
            },
            "recording-start",
        ))
        .unwrap()
        .as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::RecordingStatus {
                ok: true,
                message,
                active: true,
            }
        }] if message == "Recording started"
    ));
    assert!(audio.is_recording().unwrap());
    audio
        .test_push_recording_samples(&[0, i16::MAX, i16::MIN, -1])
        .unwrap();
    assert!(matches!(
        adapter
            .handle_platform_effect(&request(
                RuntimePlatformEffect::RecordingStop,
                "recording-stop",
            ))
            .unwrap()
            .as_slice(),
        []
    ));
    assert!(matches!(
        adapter.await_recording_status(),
        RuntimeStoreResult::RecordingStatus {
            ok: true,
            message,
            active: false,
        } if message == "Recording saved"
    ));
    assert!(!audio.is_recording().unwrap());
    assert!(audio.poll_recording_status().is_none());

    let path = std::fs::read_dir(&recordings)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().and_then(|extension| extension.to_str()) == Some("wav"))
        .expect("final Orange recording");
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 2);
    assert_eq!(
        u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        44_100
    );
    assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16);
    assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 8);
    assert_eq!(&bytes[44..], &[0, 0, 0xff, 0x7f, 0, 0x80, 0xff, 0xff]);

    let _ = std::fs::remove_dir_all(store.parent().unwrap());
    let _ = std::fs::remove_dir_all(samples);
}

#[test]
fn orange_recording_directory_failure_is_typed_and_does_not_stop_runtime() {
    let (store, samples) = directories();
    let recordings = store.parent().unwrap().join("recordings-file");
    std::fs::create_dir_all(store.parent().unwrap()).unwrap();
    std::fs::write(&recordings, b"not a directory").unwrap();
    let (audio, _, _, _) = test_service_with_recording_dir(recordings);
    let mut adapter = PiHostAdapter::with_directories(
        audio.clone(),
        store.clone(),
        samples.clone(),
        Arc::new(|_| {}),
        false,
    )
    .unwrap();

    let error = adapter
        .handle_platform_effect(&request(
            RuntimePlatformEffect::RecordingStartAudio { max_minutes: 1 },
            "recording-failure",
        ))
        .unwrap_err();
    assert_eq!(error.facts.code, RuntimeErrorCode::OperationFailed);
    assert!(!audio.is_recording().unwrap());
    assert!(!adapter.shutdown_pending());

    let _ = std::fs::remove_dir_all(store.parent().unwrap());
    let _ = std::fs::remove_dir_all(samples);
}

#[test]
fn orange_recording_stop_failure_preserves_error_detail() {
    let (store, samples) = directories();
    let recordings = store.parent().unwrap().join("recordings");
    let (audio, _, _, _) = test_service_with_recording_dir(recordings.clone());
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
    let mut adapter = PiHostAdapter::with_directories(
        audio.clone(),
        store.clone(),
        samples.clone(),
        Arc::new(|_| {}),
        false,
    )
    .unwrap();

    assert!(adapter
        .handle_platform_effect(&request(
            RuntimePlatformEffect::RecordingStop,
            "recording-stop-error",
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
    let _ = std::fs::remove_dir_all(store.parent().unwrap());
    let _ = std::fs::remove_dir_all(samples);
}

#[test]
fn orange_power_save_stops_recording_before_power_submission() {
    let (store, samples) = directories();
    let recordings = store.parent().unwrap().join("recordings");
    let (audio, _, _, _) = test_service_with_recording_dir(recordings);
    let mut adapter = PiHostAdapter::with_directories(
        audio.clone(),
        store.clone(),
        samples.clone(),
        Arc::new(|_| {}),
        false,
    )
    .unwrap();
    audio.start_recording(1).unwrap();
    adapter.core.recovery_save_status = Some(Ok(()));

    assert_eq!(adapter.save_recovery_for_power(), Ok(()));
    assert!(!audio.is_recording().unwrap());

    let _ = std::fs::remove_dir_all(store.parent().unwrap());
    let _ = std::fs::remove_dir_all(samples);
}
