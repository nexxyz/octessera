use super::export_gate_session_tests::*;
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
