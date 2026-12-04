use super::*;
use crate::usb_config::UsbAudioOut;
use playback_runtime::{
    HostMessage, RuntimeErrorCode, RuntimePlatformEffect, RuntimePlatformRequest,
    RuntimeStoreResult,
};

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
    entered_rx
        .recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD)
        .expect("store gate entered");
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
