//! An open session's lifetime: reopening keeps its code and deadline, and every way it ends
//! tells the device card it closed, answered with the request that opened it.

use super::close_race_tests::wait_for_server_exit;
use super::tests::{request, service, transfer_request, transfer_status};
use super::*;
use playback_runtime::{
    RuntimePlatformEffect, RuntimePlatformRequest, RuntimeUserDataTransferPhase,
};
use std::fs;
use std::time::Duration;

#[test]
fn reopen_preserves_code_and_deadline_and_returns_remaining_lifetime() {
    let (service, root) = service("reopen");
    let first = transfer_request("open-first", 1);
    let (first_status, first_id, first_revision) = transfer_status(service.open(&first));
    assert_eq!(first_status.phase, RuntimeUserDataTransferPhase::Ready);
    assert_eq!(first_id, "open-first");
    assert_eq!(first_revision, Some(1));
    let first_code = first_status.code.clone();
    let first_url = first_status.url.clone();
    let deadline = session_deadline(&service).unwrap();

    std::thread::sleep(Duration::from_millis(5));
    let second = transfer_request("open-second", 2);
    let (second_status, second_id, second_revision) = transfer_status(service.open(&second));
    assert_eq!(second_status.phase, RuntimeUserDataTransferPhase::Ready);
    assert_eq!(second_status.code, first_code);
    assert_eq!(second_status.url, first_url);
    assert!(second_status.expires_in_seconds.unwrap() <= first_status.expires_in_seconds.unwrap());
    assert_eq!(session_deadline(&service), Some(deadline));
    assert_eq!(second_id, "open-second");
    assert_eq!(second_revision, Some(2));
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn close_expiry_and_auth_revocation_emit_closed_with_their_open_identity() {
    let (service, root) = service("closed-status");
    let open = transfer_request("close-open", 3);
    let _ = service.open(&open);
    let close_request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::UserDataTransferClose,
        "close-request".into(),
        Some(4),
    );
    let (closed, request_id, revision) = transfer_status(service.close(&close_request));
    assert_eq!(closed.phase, RuntimeUserDataTransferPhase::Closed);
    assert_eq!(request_id, "close-request");
    assert_eq!(revision, Some(4));

    wait_for_server_exit(&service);
    let open = transfer_request("expiry-open", 5);
    let _ = service.open(&open);
    service
        .inner
        .state
        .lock()
        .unwrap()
        .session
        .as_mut()
        .unwrap()
        .expires_at = Instant::now() - Duration::from_secs(1);
    service.expire_if_needed();
    let (closed, request_id, revision) = transfer_status(service.take_runtime_status().unwrap());
    assert_eq!(closed.phase, RuntimeUserDataTransferPhase::Closed);
    assert_eq!(request_id, "expiry-open");
    assert_eq!(revision, Some(5));

    wait_for_server_exit(&service);
    let open = transfer_request("auth-open", 6);
    let _ = service.open(&open);
    for _ in 0..MAX_AUTH_FAILURES {
        assert_eq!(
            request(&service, "GET", "/restore/status", "wrong", &[], "").0,
            401
        );
    }
    let (closed, request_id, revision) = transfer_status(service.take_runtime_status().unwrap());
    assert_eq!(closed.phase, RuntimeUserDataTransferPhase::Closed);
    assert_eq!(request_id, "auth-open");
    assert_eq!(revision, Some(6));
    let _ = fs::remove_dir_all(root);
}

fn session_deadline(service: &UserDataTransferService) -> Option<Instant> {
    let state = service.inner.state.lock().unwrap();
    state.session.as_ref().map(|session| session.expires_at)
}
