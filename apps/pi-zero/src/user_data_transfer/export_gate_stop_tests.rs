use super::export_gate_session_tests::*;
use super::restore_tests::{restore_archive, restore_request};
use super::*;
use playback_runtime::RuntimeUserDataTransferPhase;
use std::fs;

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

    assert!(service.transport_stop_requested().is_some());
    service.transport_stopped(service.transport_stop_requested().unwrap());
    service.join_restore_worker();
    let status = restore_request(&service, "GET", "/restore/status", &code, &[]);
    assert!(String::from_utf8(status.1).unwrap().contains("restored"));
    service.store_write_barrier().acknowledge();
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn the_hold_is_set_before_the_transport_state_is_read() {
    let (service, root, code) = open("export-gate-order");
    let hold = service.playback_hold_flag();
    // The fresh-state wait must end on the publication below, not on a clock a loaded host can outrun.
    service
        .inner
        .fresh_transport_ms
        .store(30_000, Ordering::Relaxed);
    let asker = service.clone();
    let request = thread::spawn(move || export_response(&asker, &code));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !hold.load(Ordering::Acquire) {
        assert!(Instant::now() < deadline, "the export never took the hold");
        thread::sleep(Duration::from_millis(1));
    }

    // A Play the runner took just before the hold, published only now. The export may not have
    // started waiting yet, so publish until it asks.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        service.observe_transport_playing(true);
        let asked = phase_shown(&service, &RuntimeUserDataTransferPhase::ConfirmExport);
        if asked {
            break;
        }
        assert!(Instant::now() < deadline, "the export never asked");
        thread::sleep(Duration::from_millis(5));
    }
    assert!(hold.load(Ordering::Acquire));
    assert!(!input(&service, BACK));
    let (status, body) = request.join().unwrap();
    assert_eq!(status, 409);
    assert!(body.contains("export_declined"), "{body}");
    assert!(!hold.load(Ordering::Acquire));
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_restore_stops_the_transport_even_when_the_published_state_says_stopped() {
    let (service, root, code) = open("export-gate-restore-stale");
    let archive = restore_archive(&service, false);
    assert_eq!(
        restore_request(&service, "POST", "/restore", &code, &archive).0,
        202
    );
    // A Play pressed just before Main is not published yet: the board still reads stopped.
    service.observe_transport_playing(false);

    assert!(!input(&service, MAIN));

    assert!(service.playback_hold_flag().load(Ordering::Acquire));
    assert!(service.transport_stop_requested().is_some());
    thread::sleep(Duration::from_millis(150));
    let status = restore_request(&service, "GET", "/restore/status", &code, &[]);
    assert!(String::from_utf8(status.1).unwrap().contains("restoring"));
    service.transport_stopped(service.transport_stop_requested().unwrap());
    service.join_restore_worker();
    let status = restore_request(&service, "GET", "/restore/status", &code, &[]);
    assert!(String::from_utf8(status.1).unwrap().contains("restored"));
    assert!(!service.playback_hold_flag().load(Ordering::Acquire));
    service.store_write_barrier().acknowledge();
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_stopped_export_without_a_stop_acknowledgement_is_refused_before_it_runs() {
    let (service, root, code) = open("export-gate-no-ack");
    // Nothing acknowledges the stop here, so the wait must run out; keep it short.
    service
        .inner
        .transport_stop_ms
        .store(100, Ordering::Relaxed);

    let (status, body) = restore_request(&service, "GET", "/export", &code, &[]);

    assert_eq!(status, 503);
    assert!(String::from_utf8_lossy(&body).contains("playback_not_stopped"));
    assert!(service.transport_stop_requested().is_none());
    assert!(!service.playback_hold_flag().load(Ordering::Acquire));
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_restore_that_cannot_stop_playback_fails_unchanged_before_the_backup() {
    let (service, root, code) = open("export-gate-restore-no-ack");
    // Nothing acknowledges the stop here, so the wait must run out; keep it short.
    service
        .inner
        .transport_stop_ms
        .store(100, Ordering::Relaxed);
    let archive = restore_archive(&service, false);
    assert_eq!(
        restore_request(&service, "POST", "/restore", &code, &archive).0,
        202
    );

    assert!(!input(&service, MAIN));
    service.join_restore_worker();

    let status = restore_request(&service, "GET", "/restore/status", &code, &[]);
    assert!(String::from_utf8(status.1).unwrap().contains("failed"));
    assert!(service.transport_stop_requested().is_none());
    assert!(queued_results(&service).iter().any(|result| matches!(
        result,
        RuntimeStoreResult::UserDataRestoreStatus { status }
            if status.phase == playback_runtime::RuntimeUserDataRestorePhase::FailedUnchanged
    )));
    assert!(!service.playback_hold_flag().load(Ordering::Acquire));
    service.store_write_barrier().acknowledge();
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_restore_releases_the_hold_before_it_publishes_that_it_finished() {
    let (service, root, code) = open("export-gate-restore-order");
    let archive = restore_archive(&service, false);
    assert_eq!(
        restore_request(&service, "POST", "/restore", &code, &archive).0,
        202
    );
    let _acker = StopAcker::start(&service);
    let hold = service.playback_hold_flag();

    assert!(!input(&service, MAIN));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let finished = {
            let state = service.inner.state.lock().unwrap();
            let finished = matches!(state.restore, RestoreState::Finished { .. });
            assert!(
                !finished || !hold.load(Ordering::Acquire),
                "the restore was published as finished while it still held playback"
            );
            finished
        };
        if finished {
            break;
        }
        assert!(Instant::now() < deadline, "the restore never finished");
        thread::sleep(Duration::from_millis(1));
    }
    service.join_restore_worker();
    service.store_write_barrier().acknowledge();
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
