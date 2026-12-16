use super::restore_tests::{restore_archive, restore_request, restore_service_without_loop};
use super::*;
use playback_runtime::RuntimeUserDataTransferPhase;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::AtomicBool;

const MAIN: &str = r#"{"type":"encoder_press","id":"main"}"#;
const BACK: &str = r#"{"type":"button_a","pressed":true}"#;

fn input(service: &UserDataTransferService, json: &str) -> bool {
    service.handle_physical_input(&serde_json::from_str(json).unwrap())
}

fn open(name: &str) -> (UserDataTransferService, std::path::PathBuf, String) {
    let (service, root) = restore_service_without_loop(name);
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
struct StopAcker {
    done: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl StopAcker {
    fn start(service: &UserDataTransferService) -> Self {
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

fn phase_shown(service: &UserDataTransferService, phase: &RuntimeUserDataTransferPhase) -> bool {
    queued_results(service).into_iter().any(|result| {
        matches!(&result, RuntimeStoreResult::UserDataTransferStatus { status } if status.phase == *phase)
    })
}

fn wait_for_phase(service: &UserDataTransferService, phase: RuntimeUserDataTransferPhase) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if phase_shown(service, &phase) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("the transfer card never showed {phase:?}");
}

/// Sends an export request like curl does: the client keeps its side open while it waits.
fn start_export(service: &UserDataTransferService, code: &str) -> TcpStream {
    let endpoint = service.test_endpoint().unwrap();
    let mut stream = TcpStream::connect(endpoint).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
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
fn export_response(service: &UserDataTransferService, code: &str) -> (u16, String) {
    let mut stream = start_export(service, code);
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let response = String::from_utf8_lossy(&bytes).into_owned();
    let status = response.split(' ').nth(1).unwrap().parse().unwrap();
    (status, response)
}

fn export_while_asking(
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

struct WatchingMemory {
    hold: Arc<AtomicBool>,
    calls: Arc<Mutex<Vec<(&'static str, bool)>>>,
}

impl crate::audio_priority::ProcessMemory for WatchingMemory {
    fn resident_pages(&self) -> Vec<usize> {
        Vec::new()
    }
    fn unlock(&self) {
        let held = self.hold.load(Ordering::Acquire);
        self.calls.lock().unwrap().push(("unlock", held));
    }
    fn return_free(&self) {
        let held = self.hold.load(Ordering::Acquire);
        self.calls.lock().unwrap().push(("trim", held));
    }
    fn lock(&self) -> Result<(), String> {
        let held = self.hold.load(Ordering::Acquire);
        self.calls.lock().unwrap().push(("lock", held));
        Ok(())
    }
    fn touch_pages(&self, _pages: &[usize]) -> usize {
        0
    }
}

#[test]
fn playback_stays_held_until_the_memory_lock_is_back() {
    let (service, root, _code) = open("export-gate-hold");
    let _acker = StopAcker::start(&service);
    let hold = service.playback_hold_flag();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let memory = WatchingMemory {
        hold: hold.clone(),
        calls: calls.clone(),
    };

    let held_during_work = export_gate::run_export(&service.inner, memory, &|| false, || {
        hold.load(Ordering::Acquire)
    })
    .ok()
    .unwrap();

    assert!(held_during_work);
    assert!(!hold.load(Ordering::Acquire));
    assert_eq!(
        *calls.lock().unwrap(),
        [("unlock", true), ("trim", true), ("lock", true)]
    );
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn a_failed_export_still_relocks_before_playback_is_released() {
    let (service, root, _code) = open("export-gate-hold-error");
    let _acker = StopAcker::start(&service);
    let hold = service.playback_hold_flag();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let memory = WatchingMemory {
        hold: hold.clone(),
        calls: calls.clone(),
    };

    let result: Result<Result<(), String>, _> =
        export_gate::run_export(&service.inner, memory, &|| false, || {
            Err("plan failed".to_string())
        });

    assert!(matches!(result, Ok(Err(_))));
    assert!(!hold.load(Ordering::Acquire));
    assert_eq!(calls.lock().unwrap().last(), Some(&("lock", true)));
    service.stop();
    let _ = fs::remove_dir_all(root);
}

#[test]
fn an_http_export_releases_the_playback_hold_when_it_ends() {
    let (service, root, code) = open("export-gate-hold-http");
    let _acker = StopAcker::start(&service);
    let hold = service.playback_hold_flag();
    assert!(!hold.load(Ordering::Acquire));

    assert_eq!(
        restore_request(&service, "GET", "/export", &code, &[]).0,
        200
    );

    assert!(!hold.load(Ordering::Acquire));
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

#[test]
fn a_client_that_hangs_up_during_the_question_drops_it_without_stopping_playback() {
    let (service, root, code) = open("export-gate-hangup");
    service.observe_transport_playing(true);
    let hold = service.playback_hold_flag();
    let stream = start_export(&service, &code);
    wait_for_phase(&service, RuntimeUserDataTransferPhase::ConfirmExport);
    assert!(hold.load(Ordering::Acquire));

    drop(stream);

    let deadline = Instant::now() + Duration::from_secs(5);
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
