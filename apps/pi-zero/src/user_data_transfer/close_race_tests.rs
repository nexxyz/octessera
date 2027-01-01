use super::restore_tests::{restore_archive, restore_request, restore_service};
use super::*;
use playback_runtime::{RuntimePlatformEffect, RuntimePlatformRequest};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::{Duration, Instant};

fn close_request() -> RuntimePlatformRequest {
    RuntimePlatformRequest::new(
        RuntimePlatformEffect::UserDataTransferClose,
        "close".into(),
        None,
    )
}

/// Stop service from the card, answering its question with Main when a transfer runs.
pub(super) fn stop_service(service: &UserDataTransferService) {
    service.close(&close_request());
    service.test_press(&serde_json::json!({"type": "encoder_press", "id": "main"}));
}

/// Runs `close` while the test holds an upload's staging, so a close that waited for the upload
/// never returns.
fn close_while_the_upload_is_held(
    service: &UserDataTransferService,
    close: fn(&UserDataTransferService),
) {
    let (closed_tx, closed) = std::sync::mpsc::channel();
    let service = service.clone();
    thread::spawn(move || {
        close(&service);
        let _ = closed_tx.send(());
    });
    closed
        .recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD)
        .expect("closing waited for the upload");
}

fn transfer_entries(store: &Path) -> Vec<String> {
    fs::read_dir(store)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".user-data-"))
        .collect()
}

pub(super) fn wait_for_received_upload(store: &Path, length: u64) {
    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while Instant::now() < deadline {
        let received = fs::read_dir(store)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".user-data-upload-")
            })
            .any(|entry| fs::metadata(entry.path()).is_ok_and(|metadata| metadata.len() == length));
        if received {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
    panic!("upload body never arrived");
}

pub(super) fn wait_for_server_exit(service: &UserDataTransferService) {
    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while service
        .inner
        .server
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|join| !join.is_finished())
    {
        assert!(Instant::now() < deadline, "transfer server never stopped");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn closing_during_an_upload_never_arms_a_restore() {
    let (service, root) = restore_service("close-during-upload");
    service.start().unwrap();
    let code = service.test_code().unwrap();
    let store = service.inner.store_dir.clone();
    let original = fs::read(store.join("system.json")).unwrap();
    let archive = restore_archive(&service, false);
    let length = archive.len() as u64;
    let store_guard = service.inner.stage_gate.lock().unwrap();
    let uploader = {
        let service = service.clone();
        thread::spawn(move || restore_request(&service, "POST", "/restore", &code, &archive))
    };
    wait_for_received_upload(&store, length);
    close_while_the_upload_is_held(&service, stop_service);
    drop(store_guard);
    let (status, body) = uploader.join().unwrap();

    assert_eq!(status, 410);
    assert_eq!(body, br#"{"error":"transfer_closed"}"#);
    assert!(!service.confirm_pending_restore(true));
    assert!(transfer_entries(&store).is_empty());
    assert_eq!(fs::read(store.join("system.json")).unwrap(), original);
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn reopening_while_an_upload_still_finishes_reports_still_closing() {
    let (service, root) = restore_service("reopen-while-closing");
    service.start().unwrap();
    let code = service.test_code().unwrap();
    let store = service.inner.store_dir.clone();
    let archive = restore_archive(&service, false);
    let length = archive.len() as u64;
    let store_guard = service.inner.stage_gate.lock().unwrap();
    let uploader = {
        let service = service.clone();
        thread::spawn(move || restore_request(&service, "POST", "/restore", &code, &archive))
    };
    wait_for_received_upload(&store, length);
    close_while_the_upload_is_held(&service, |service| {
        service.close(&close_request());
        service.close(&close_request());
    });

    assert_eq!(
        service.start(),
        Err("Still closing, try again in a moment".to_string())
    );
    drop(store_guard);
    assert_eq!(uploader.join().unwrap().0, 410);
    wait_for_server_exit(&service);
    service.start().unwrap();
    assert!(service.test_code().is_some());
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn closing_during_a_mid_body_upload_aborts_it_and_allows_reopening() {
    let (service, root) = restore_service("close-mid-body");
    service.start().unwrap();
    let endpoint = service.test_endpoint().unwrap();
    let code = service.test_code().unwrap();
    let store = service.inner.store_dir.clone();
    let mut stream = TcpStream::connect(endpoint).unwrap();
    write!(
        stream,
        "POST /restore HTTP/1.1\r\nHost: {endpoint}\r\nX-Octessera-Transfer-Code: {code}\r\nContent-Length: 1000000\r\n\r\n"
    )
    .unwrap();
    stream.write_all(&[0; 16 * 1024]).unwrap();
    wait_for_received_upload(&store, 16 * 1024);

    stop_service(&service);
    let _ = stream.write_all(&[0]);
    stream
        .set_read_timeout(Some(crate::test_hang_guard::TEST_HANG_GUARD))
        .unwrap();
    let mut response = Vec::new();
    let _ = stream.read_to_end(&mut response);

    assert!(!response.starts_with(b"HTTP/1.1 202"));
    assert!(!service.confirm_pending_restore(true));
    wait_for_server_exit(&service);
    assert!(transfer_entries(&store).is_empty());
    service.start().unwrap();
    service.stop();
    let _ = fs::remove_dir_all(root);
}

/// A transfer still running when the session's 15 minutes run out finishes: the session closes
/// once it is done, not in the middle of a long media backup or upload.
#[test]
fn the_session_outlives_its_deadline_while_a_transfer_runs() {
    let (service, root) = restore_service("expiry-mid-body");
    service.start().unwrap();
    let endpoint = service.test_endpoint().unwrap();
    let code = service.test_code().unwrap();
    let store = service.inner.store_dir.clone();
    let mut stream = TcpStream::connect(endpoint).unwrap();
    write!(
        stream,
        "POST /restore HTTP/1.1\r\nHost: {endpoint}\r\nX-Octessera-Transfer-Code: {code}\r\nContent-Length: 1000000\r\n\r\n"
    )
    .unwrap();
    stream.write_all(&[0; 16 * 1024]).unwrap();
    wait_for_received_upload(&store, 16 * 1024);

    service.test_end_lifetime();
    service.expire_if_needed();
    stream.write_all(&[0; 16 * 1024]).unwrap();
    wait_for_received_upload(&store, 32 * 1024);
    assert_eq!(service.test_code(), Some(code));

    drop(stream);
    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while service.test_code().is_some() {
        assert!(Instant::now() < deadline, "the session never closed");
        service.expire_if_needed();
        thread::sleep(Duration::from_millis(5));
    }
    wait_for_server_exit(&service);
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_request_after_the_deadline_is_refused() {
    let (service, root) = restore_service("expiry-refuses");
    service.start().unwrap();
    let code = service.test_code().unwrap();
    service.test_end_lifetime();
    assert_eq!(
        restore_request(&service, "GET", "/restore/status", &code, b"").0,
        410
    );
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_bundle_uploaded_across_the_deadline_can_still_be_confirmed() {
    let (service, root) = restore_service("expiry-confirm");
    service.start().unwrap();
    let endpoint = service.test_endpoint().unwrap();
    let code = service.test_code().unwrap();
    let store = service.inner.store_dir.clone();
    let archive = restore_archive(&service, false);
    let (head, tail) = archive.split_at(16 * 1024);
    let mut stream = TcpStream::connect(endpoint).unwrap();
    write!(
        stream,
        "POST /restore HTTP/1.1\r\nHost: {endpoint}\r\nX-Octessera-Transfer-Code: {code}\r\nContent-Length: {}\r\n\r\n",
        archive.len()
    )
    .unwrap();
    stream.write_all(head).unwrap();
    wait_for_received_upload(&store, head.len() as u64);

    service.test_end_lifetime();
    service.expire_if_needed();
    stream.write_all(tail).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 202"), "{response}");
    service.expire_if_needed();
    assert_eq!(service.test_code(), Some(code));
    assert!(service.confirm_pending_restore(true));
    service.stop();
    let _ = fs::remove_dir_all(root);
}

/// Opening Backup / Restore again while an upload outlives the deadline gives the session a new
/// 15 minutes under the same code: the card's code works and its time is true, and the upload
/// still finishes.
#[test]
fn reopening_past_the_deadline_during_a_transfer_renews_the_same_code() {
    let (service, root) = restore_service("expiry-reopen");
    service.start().unwrap();
    let endpoint = service.test_endpoint().unwrap();
    let code = service.test_code().unwrap();
    let store = service.inner.store_dir.clone();
    let archive = restore_archive(&service, false);
    let (head, tail) = archive.split_at(16 * 1024);
    let mut stream = TcpStream::connect(endpoint).unwrap();
    write!(
        stream,
        "POST /restore HTTP/1.1\r\nHost: {endpoint}\r\nX-Octessera-Transfer-Code: {code}\r\nContent-Length: {}\r\n\r\n",
        archive.len()
    )
    .unwrap();
    stream.write_all(head).unwrap();
    wait_for_received_upload(&store, head.len() as u64);
    service.test_end_lifetime();

    let status = service.start_session(None).unwrap();
    assert_eq!(status.code.as_deref(), Some(code.as_str()));
    assert_eq!(status.expires_in_seconds, Some(15 * 60));

    stream.write_all(tail).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 202"), "{response}");
    assert_ne!(
        restore_request(&service, "GET", "/restore/status", &code, b"").0,
        410
    );
    service.stop();
    let _ = fs::remove_dir_all(root);
}

/// A restore staged before the deadline that times out after it reports timed_out, then the
/// session closes.
#[test]
fn a_staged_restore_that_times_out_past_the_deadline_reports_timed_out() {
    let (service, root) = restore_service("expiry-timeout");
    service.start().unwrap();
    let code = service.test_code().unwrap();
    let archive = restore_archive(&service, false);
    assert_eq!(
        restore_request(&service, "POST", "/restore", &code, &archive).0,
        202
    );
    service.test_end_lifetime();
    if let Ok(mut state) = service.inner.state.lock() {
        if let RestoreState::Pending(pending) = &mut state.restore {
            pending.expires_at = Instant::now();
        }
    }
    service.expire_if_needed();
    let state = service.inner.state.lock().unwrap();
    assert!(matches!(
        state.restore,
        RestoreState::Finished {
            outcome: RestoreOutcome::TimedOut,
            ..
        }
    ));
    assert!(state.session.is_none());
    drop(state);
    service.stop();
    let _ = fs::remove_dir_all(root);
}
