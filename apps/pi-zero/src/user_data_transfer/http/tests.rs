use super::*;
use crate::user_data_transfer::restore_tests::{restore_request, restore_service};
use std::io::Read;
use std::net::Shutdown;

fn status_without_code(service: &UserDataTransferService, path: &str) -> u16 {
    let endpoint = service.test_endpoint().unwrap();
    let mut stream = TcpStream::connect(endpoint).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
        endpoint.port()
    )
    .unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response.split(' ').nth(1).unwrap().parse().unwrap()
}

#[test]
fn requests_without_a_code_do_not_revoke_the_session_but_wrong_codes_do() {
    let (service, root) = restore_service("favicon-no-revoke");
    service.start().unwrap();
    let code = service.test_code().unwrap();
    for _ in 0..MAX_AUTH_FAILURES * 2 {
        assert_eq!(status_without_code(&service, "/favicon.ico"), 401);
    }
    assert_eq!(service.test_code(), Some(code.clone()));
    assert_eq!(
        restore_request(&service, "GET", "/restore/status", &code, &[]).0,
        200
    );
    for _ in 0..MAX_AUTH_FAILURES {
        assert_eq!(
            restore_request(&service, "GET", "/restore/status", "wrong", &[]).0,
            401
        );
    }
    assert!(service.test_code().is_none());
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn media_export_collects_media_without_the_store_lock() {
    let (service, root) = restore_service("export-unlocked-media");
    let inner = service.inner.clone();
    let mut collected = false;
    let plan = user_export_plan(&inner, true, || {
        collected = true;
        assert!(inner.store_lock.try_lock().is_ok());
        Ok(Vec::new())
    })
    .unwrap();
    assert!(collected);
    assert!(plan.media.is_empty());
    let _ = fs::remove_dir_all(root);
}
