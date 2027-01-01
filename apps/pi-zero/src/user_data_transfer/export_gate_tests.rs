use super::export_gate_test_support::*;
use super::restore_tests::{restore_archive, restore_request};
use super::*;
use playback_runtime::RuntimeUserDataTransferPhase;
use std::fs;

#[test]
fn an_export_while_stopped_asks_nothing() {
    let (service, root, code) = open("export-gate-stopped");
    let _acker = StopAcker::start(&service);

    let (status, _) = restore_request(&service, "GET", "/export", &code, &[]);

    assert_eq!(status, 200);
    assert!(!queued_results(&service).iter().any(|result| matches!(
        result,
        RuntimeStoreResult::UserDataTransferStatus { status }
            if status.phase == RuntimeUserDataTransferPhase::ConfirmExport
    )));
    assert!(service.transport_stop_requested().is_none());
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn confirming_an_export_while_playing_stops_playback_and_exports() {
    let (service, root, code) = open("export-gate-confirm");

    let (status, _) = export_while_asking(&service, &code, |service| {
        assert!(!input(service, MAIN));
        assert!(service.transport_stop_requested().is_some());
        service.transport_stopped(service.transport_stop_requested().unwrap());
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
    assert!(service.transport_stop_requested().is_none());
    assert!(!service.playback_hold_flag().load(Ordering::Acquire));
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_unanswered_export_question_times_out_with_an_error() {
    let (service, root, code) = open("export-gate-timeout");
    // Nobody answers the question, so the timeout is the point; keep it short.
    service
        .inner
        .export_confirm_ms
        .store(150, Ordering::Relaxed);

    let (status, body) = export_while_asking(&service, &code, |_| {});

    assert_eq!(status, 409);
    assert!(body.contains("export_not_confirmed"), "{body}");
    assert!(!service.playback_hold_flag().load(Ordering::Acquire));
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_client_that_hangs_up_during_the_question_drops_it_without_stopping_playback() {
    let (service, root, code) = open("export-gate-hangup");
    service.observe_transport_playing(true);
    let hold = service.playback_hold_flag();
    let stream = start_export(&service, &code);
    wait_for_phase(&service, RuntimeUserDataTransferPhase::ConfirmExport);
    assert!(hold.load(Ordering::Acquire));

    drop(stream);

    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while hold.load(Ordering::Acquire) {
        assert!(Instant::now() < deadline, "the question stayed up");
        thread::sleep(Duration::from_millis(10));
    }
    assert!(service.transport_stop_requested().is_none());
    assert!(matches!(
        service.inner.state.lock().unwrap().export,
        ExportGate::Idle
    ));
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_export_that_meets_a_waiting_restore_says_so() {
    let (service, root, code) = open("export-gate-busy");
    let archive = restore_archive(&service, false);
    assert_eq!(
        restore_request(&service, "POST", "/restore", &code, &archive).0,
        202
    );

    let (status, body) = restore_request(&service, "GET", "/export", &code, &[]);

    assert_eq!(status, 409);
    assert!(
        String::from_utf8_lossy(&body).contains("waiting for Main or Back"),
        "{}",
        String::from_utf8_lossy(&body)
    );
    assert!(!input(&service, BACK));
    service.stop();
    let _ = fs::remove_dir_all(root);
}
