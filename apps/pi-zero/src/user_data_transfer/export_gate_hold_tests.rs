use super::export_gate_test_support::*;
use super::restore_tests::restore_request;
use super::*;
use std::fs;
use std::sync::atomic::AtomicBool;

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
fn the_hold_is_set_before_the_transport_state_is_read() {
    let (service, root, code) = open("export-gate-order");
    let hold = service.playback_hold_flag();
    // The fresh-state wait must end on the publication below, not on a clock a loaded host can outrun.
    service.inner.fresh_transport_ms.store(
        crate::test_hang_guard::TEST_HANG_GUARD.as_millis() as u64,
        Ordering::Relaxed,
    );
    let asker = service.clone();
    let request = thread::spawn(move || export_response(&asker, &code));
    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while !hold.load(Ordering::Acquire) {
        assert!(Instant::now() < deadline, "the export never took the hold");
        thread::sleep(Duration::from_millis(1));
    }

    // A Play the runner took just before the hold, published only now. The export may not have
    // started waiting yet, so publish until it asks.
    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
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
