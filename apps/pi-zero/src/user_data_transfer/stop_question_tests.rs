//! Stop service while a backup or upload runs asks first, through the board's Main and Back as
//! the other Backup / Restore questions do.

use super::close_race_tests::wait_for_received_upload;
use super::export_gate_test_support::{input, BACK, MAIN};
use super::lifecycle_tests::transfer_phase;
use super::restore_tests::{restore_archive, restore_service};
use super::*;
use playback_runtime::{
    RuntimePlatformEffect, RuntimePlatformRequest, RuntimeUserDataTransferPhase::*,
};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Instant;

fn close(service: &UserDataTransferService, revision: u64) -> HostMessage {
    service.close(&RuntimePlatformRequest::new(
        RuntimePlatformEffect::UserDataTransferClose,
        format!("close-{revision}"),
        Some(revision),
    ))
}

#[test]
fn stop_service_during_an_upload_asks_and_back_keeps_it_running() {
    let (service, root) = restore_service("stop-asks");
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

    assert_eq!(transfer_phase(close(&service, 2)), ConfirmStop);
    assert!(!input(&service, BACK), "Back answers the question");
    assert_eq!(
        transfer_phase(service.take_runtime_status().unwrap()),
        Ready
    );
    stream.write_all(&[0; 16 * 1024]).unwrap();
    wait_for_received_upload(&store, 32 * 1024);
    assert_eq!(service.test_code(), Some(code));

    assert_eq!(transfer_phase(close(&service, 3)), ConfirmStop);
    assert!(!input(&service, MAIN), "Main answers the question");
    assert_eq!(
        transfer_phase(service.take_runtime_status().unwrap()),
        Closed
    );
    assert_eq!(service.test_code(), None);
    drop(stream);
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn stop_service_with_nothing_running_closes_at_once() {
    let (service, root) = restore_service("stop-idle");
    service.start().unwrap();
    assert_eq!(transfer_phase(close(&service, 2)), Closed);
    assert_eq!(service.test_code(), None);
    assert!(input(&service, MAIN), "no question left to answer");
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_transfer_ending_while_stop_service_is_asked_stops_the_service() {
    let (service, root) = restore_service("stop-asked-ends");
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
    assert_eq!(transfer_phase(close(&service, 2)), ConfirmStop);

    drop(stream);
    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while service.test_code().is_some() && Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(service.test_code(), None, "the service stopped");
    let mut last = None;
    while let Some(status) = service.take_runtime_status() {
        last = Some(transfer_phase(status));
    }
    assert_eq!(last, Some(Closed));
    assert!(input(&service, MAIN), "no question left to answer");
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_upload_staging_a_restore_while_stop_service_is_asked_asks_restore_backup_instead() {
    let (service, root) = restore_service("stop-asked-restore");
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
    assert_eq!(transfer_phase(close(&service, 2)), ConfirmStop);

    stream.write_all(tail).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 202"), "{response}");
    let mut last = None;
    while let Some(status) = service.take_runtime_status() {
        last = Some(transfer_phase(status));
    }
    assert_eq!(last, Some(ConfirmRestore));
    assert_eq!(service.test_code(), Some(code.clone()), "still running");

    assert!(!input(&service, BACK), "Back answers Restore backup?");
    assert_eq!(service.test_code(), Some(code), "Back keeps the service");
    assert_eq!(transfer_phase(close(&service, 3)), Closed);
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_main_press_meant_for_stop_service_does_not_confirm_a_restore_the_card_has_not_shown() {
    let (service, root) = restore_service("stop-asked-press-race");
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
    assert_eq!(transfer_phase(close(&service, 2)), ConfirmStop);
    stream.write_all(tail).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 202"), "{response}");

    let main = serde_json::from_str(MAIN).unwrap();
    assert!(
        !service.handle_physical_input(&main, Some(ConfirmStop)),
        "the press meant for Stop service? is used up"
    );
    assert!(
        matches!(
            service.inner.state.lock().unwrap().restore,
            RestoreState::Pending(_)
        ),
        "the restore still waits for its own answer"
    );
    assert_eq!(service.test_code(), Some(code.clone()), "still running");

    let mut last = None;
    while let Some(status) = service.take_runtime_status() {
        last = Some(transfer_phase(status));
    }
    assert_eq!(last, Some(ConfirmRestore));
    assert!(
        !service.handle_physical_input(&serde_json::from_str(BACK).unwrap(), last),
        "Back answers the Restore backup? the card now shows"
    );
    assert!(matches!(
        service.inner.state.lock().unwrap().restore,
        RestoreState::Finished {
            outcome: RestoreOutcome::Cancelled,
            ..
        }
    ));
    assert_eq!(service.test_code(), Some(code), "Back keeps the service");
    service.stop();
    let _ = fs::remove_dir_all(root);
}
