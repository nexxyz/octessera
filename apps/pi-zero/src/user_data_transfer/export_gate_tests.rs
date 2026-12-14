use super::restore_tests::{restore_archive, restore_request, restore_service};
use super::*;
use playback_runtime::RuntimeUserDataTransferPhase;
use std::fs;

const MAIN: &str = r#"{"type":"encoder_press","id":"main"}"#;
const BACK: &str = r#"{"type":"button_a","pressed":true}"#;
const PLAY: &str = r#"{"type":"button_s","pressed":true}"#;

fn input(service: &UserDataTransferService, json: &str) -> bool {
    service.handle_physical_input(&serde_json::from_str(json).unwrap())
}

fn open(name: &str) -> (UserDataTransferService, std::path::PathBuf, String) {
    let (service, root) = restore_service(name);
    let request = playback_runtime::RuntimePlatformRequest::new(
        playback_runtime::RuntimePlatformEffect::UserDataTransferOpen,
        "export-gate".into(),
        Some(1),
    );
    service.start_session(Some(&request)).unwrap();
    let code = service.test_code().unwrap();
    (service, root, code)
}

fn queued_results(service: &UserDataTransferService) -> Vec<RuntimeStoreResult> {
    std::iter::from_fn(|| service.take_runtime_status())
        .filter_map(|message| match message {
            HostMessage::RuntimeResult {
                result: RuntimeStoreResult::Identified { result, .. },
            } => Some(*result),
            HostMessage::RuntimeResult { result } => Some(result),
            _ => None,
        })
        .collect()
}

fn wait_for_phase(service: &UserDataTransferService, phase: RuntimeUserDataTransferPhase) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let shown = queued_results(service).into_iter().any(|result| {
            matches!(&result, RuntimeStoreResult::UserDataTransferStatus { status } if status.phase == phase)
        });
        if shown {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the transfer card never showed {phase:?}");
}

fn export_while_asking(
    service: &UserDataTransferService,
    code: &str,
    answer: impl FnOnce(&UserDataTransferService),
) -> (u16, String) {
    service.observe_transport_playing(true);
    let asker = service.clone();
    let asker_code = code.to_string();
    let request = thread::spawn(move || {
        let (status, body) = restore_request(&asker, "GET", "/export", &asker_code, &[]);
        (status, String::from_utf8_lossy(&body).into_owned())
    });
    wait_for_phase(service, RuntimeUserDataTransferPhase::ConfirmExport);
    answer(service);
    request.join().unwrap()
}

#[test]
fn an_export_while_stopped_asks_nothing() {
    let (service, root, code) = open("export-gate-stopped");

    let (status, _) = restore_request(&service, "GET", "/export", &code, &[]);

    assert_eq!(status, 200);
    assert!(!queued_results(&service).iter().any(|result| matches!(
        result,
        RuntimeStoreResult::UserDataTransferStatus { status }
            if status.phase == RuntimeUserDataTransferPhase::ConfirmExport
    )));
    assert!(!service.transport_stop_requested());
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn confirming_an_export_while_playing_stops_playback_and_exports() {
    let (service, root, code) = open("export-gate-confirm");

    let (status, _) = export_while_asking(&service, &code, |service| {
        assert!(!input(service, MAIN));
        assert!(service.transport_stop_requested());
        service.transport_stopped();
    });

    assert_eq!(status, 200);
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn canceling_an_export_while_playing_ends_the_request_with_an_error() {
    let (service, root, code) = open("export-gate-cancel");

    let (status, body) = export_while_asking(&service, &code, |service| {
        assert!(!input(service, BACK));
    });

    assert_eq!(status, 409);
    assert!(body.contains("export_declined"), "{body}");
    assert!(body.contains("Stop playback to export"), "{body}");
    assert!(!service.transport_stop_requested());
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_unanswered_export_question_times_out_with_an_error() {
    let (service, root, code) = open("export-gate-timeout");
    service
        .inner
        .export_confirm_ms
        .store(150, Ordering::Relaxed);

    let (status, body) = export_while_asking(&service, &code, |_| {});

    assert_eq!(status, 409);
    assert!(body.contains("export_not_confirmed"), "{body}");
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn play_is_refused_with_a_toast_while_an_export_runs() {
    let (service, root, _code) = open("export-gate-play");
    let _ = queued_results(&service);
    service.inner.state.lock().unwrap().export = ExportGate::Running;

    assert!(!input(&service, PLAY));
    assert!(input(&service, r#"{"type":"button_s","pressed":false}"#));
    assert!(input(&service, r#"{"type":"button_a","pressed":true}"#));

    assert_eq!(
        queued_results(&service),
        [RuntimeStoreResult::UserDataExportStatus {
            message: "Exporting...".into()
        }]
    );
    service.inner.state.lock().unwrap().export = ExportGate::Idle;
    assert!(input(&service, PLAY));
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn confirming_a_restore_while_playing_stops_playback_before_the_backup_runs() {
    let (service, root, code) = open("export-gate-restore");
    let archive = restore_archive(&service, false);
    assert_eq!(
        restore_request(&service, "POST", "/restore", &code, &archive).0,
        202
    );
    service.observe_transport_playing(true);

    assert!(!input(&service, MAIN));

    assert!(service.transport_stop_requested());
    service.transport_stopped();
    service.join_restore_worker();
    let status = restore_request(&service, "GET", "/restore/status", &code, &[]);
    assert!(String::from_utf8(status.1).unwrap().contains("restored"));
    service.store_write_barrier().acknowledge();
    service.stop();
    let _ = fs::remove_dir_all(root);
}
