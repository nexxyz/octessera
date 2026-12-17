use super::*;
use crate::user_data_transfer::http_protocol::copy_request_body;
use crate::user_data_transfer::restore_tests::{restore_request, restore_service};
use std::io::{Read, Write};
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

#[test]
fn a_media_export_that_cannot_be_planned_says_why() {
    let (service, root) = restore_service("export-media-reason");
    let inner = service.inner.clone();
    let failure = user_export_plan(&inner, true, || {
        Err("custom sample exceeds its size limit".into())
    })
    .err()
    .unwrap();
    assert_eq!(
        failure,
        (409, "custom sample exceeds its size limit".to_string())
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_peer_outside_the_network_is_refused_before_it_sends_anything() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-transfer-peer-first");
    let service = UserDataTransferService::new(
        root.join("store"),
        root.join("samples"),
        root.join("recordings"),
        root.join("screen-recordings"),
        Arc::new(|bytes: &mut [u8]| {
            bytes.fill(1);
            Ok(())
        }),
        Arc::new(Mutex::new(())),
        TransferConfig {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
            network: TransferNetworkSource::Fixed(RegularWlan0Ipv4 {
                address: "192.168.1.20".parse().unwrap(),
                netmask: "255.255.255.0".parse().unwrap(),
            }),
            loopback_peer: false,
        },
    );
    service.start().unwrap();
    let mut stream = TcpStream::connect(service.test_endpoint().unwrap()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 403"), "{response}");
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_client_that_trickles_its_headers_runs_out_of_time() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let client = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        let trickle_until = Instant::now() + Duration::from_secs(3);
        let mut bytes = b"GET / HTTP/1.1\r\nX-Slow: "
            .iter()
            .chain(std::iter::repeat(&b'a'));
        while Instant::now() < trickle_until {
            if stream.write_all(&[*bytes.next().unwrap()]).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    });
    let (mut stream, _) = listener.accept().unwrap();
    let started = Instant::now();
    let result = read_request(&mut stream, Duration::from_millis(200));
    let elapsed = started.elapsed();
    drop(stream);
    assert!(result.is_err());
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
    client.join().unwrap();
}

/// A client trickling its upload a byte at a time is cut off once the transfer's time is up,
/// not after it finally sends the whole body.
#[test]
fn a_trickling_upload_stops_when_its_time_is_up() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let trickle = thread::spawn(move || {
        let mut client = TcpStream::connect(address).unwrap();
        for _ in 0..100 {
            if client.write_all(b"x").is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
    let (mut stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
    let path = std::env::temp_dir().join(format!("trickle-{}", std::process::id()));
    let mut file = fs::File::create(&path).unwrap();
    let started = Instant::now();
    let copied = copy_request_body(
        &mut stream,
        &mut file,
        100,
        &AtomicBool::new(false),
        started + Duration::from_millis(200),
    );
    assert!(copied.is_err());
    assert!(started.elapsed() < Duration::from_secs(1));
    drop(stream);
    trickle.join().unwrap();
    let _ = fs::remove_file(path);
}
