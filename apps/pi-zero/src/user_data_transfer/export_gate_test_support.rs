use super::restore_tests::restore_service_without_loop;
use super::*;
use playback_runtime::RuntimeUserDataTransferPhase;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::AtomicBool;

pub(super) const MAIN: &str = r#"{"type":"encoder_press","id":"main"}"#;
pub(super) const BACK: &str = r#"{"type":"button_a","pressed":true}"#;

pub(super) fn input(service: &UserDataTransferService, json: &str) -> bool {
    service.test_press(&serde_json::from_str(json).unwrap())
}

pub(super) fn open(name: &str) -> (UserDataTransferService, std::path::PathBuf, String) {
    let (service, root) = restore_service_without_loop(name);
    service.inner.transport_stop_ms.store(
        crate::test_hang_guard::TEST_HANG_GUARD.as_millis() as u64,
        Ordering::Relaxed,
    );
    let request = playback_runtime::RuntimePlatformRequest::new(
        playback_runtime::RuntimePlatformEffect::UserDataTransferOpen,
        "export-gate".into(),
        Some(1),
    );
    service.start_session(Some(&request)).unwrap();
    let code = service.test_code().unwrap();
    (service, root, code)
}

/// Plays the runtime's part: answers every stop request the way the Pi loop does.
pub(super) struct StopAcker {
    done: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl StopAcker {
    pub(super) fn start(service: &UserDataTransferService) -> Self {
        let done = Arc::new(AtomicBool::new(false));
        let (flag, service) = (done.clone(), service.clone());
        let handle = thread::spawn(move || {
            while !flag.load(Ordering::Acquire) {
                if let Some(stop) = service.transport_stop_requested() {
                    service.transport_stopped(stop);
                }
                thread::sleep(Duration::from_millis(2));
            }
        });
        Self {
            done,
            handle: Some(handle),
        }
    }
}

impl Drop for StopAcker {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub(super) fn queued_results(service: &UserDataTransferService) -> Vec<RuntimeStoreResult> {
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

pub(super) fn phase_shown(
    service: &UserDataTransferService,
    phase: &RuntimeUserDataTransferPhase,
) -> bool {
    queued_results(service).into_iter().any(|result| {
        matches!(&result, RuntimeStoreResult::UserDataTransferStatus { status } if status.phase == *phase)
    })
}

pub(super) fn wait_for_phase(
    service: &UserDataTransferService,
    phase: RuntimeUserDataTransferPhase,
) {
    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while Instant::now() < deadline {
        if phase_shown(service, &phase) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the transfer card never showed {phase:?}");
}

/// Sends an export request like curl does: the client keeps its side open while it waits.
pub(super) fn start_export(service: &UserDataTransferService, code: &str) -> TcpStream {
    let endpoint = service.test_endpoint().unwrap();
    let mut stream = TcpStream::connect(endpoint).unwrap();
    stream
        .set_read_timeout(Some(crate::test_hang_guard::TEST_HANG_GUARD))
        .unwrap();
    write!(
        stream,
        "GET /export HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Octessera-Transfer-Code: {code}\r\n\r\n",
        endpoint.port()
    )
    .unwrap();
    stream
}

/// Runs an export request that stays open until the answer, and returns its status and text.
pub(super) fn export_response(service: &UserDataTransferService, code: &str) -> (u16, String) {
    let mut stream = start_export(service, code);
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let response = String::from_utf8_lossy(&bytes).into_owned();
    let status = response.split(' ').nth(1).unwrap().parse().unwrap();
    (status, response)
}

pub(super) fn export_while_asking(
    service: &UserDataTransferService,
    code: &str,
    answer: impl FnOnce(&UserDataTransferService),
) -> (u16, String) {
    service.observe_transport_playing(true);
    let asker = service.clone();
    let asker_code = code.to_string();
    let request = thread::spawn(move || export_response(&asker, &asker_code));
    wait_for_phase(service, RuntimeUserDataTransferPhase::ConfirmExport);
    answer(service);
    request.join().unwrap()
}
