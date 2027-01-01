use super::*;
use std::time::Instant;

/// Answers each job with its number.
#[derive(Clone)]
struct Echo;

impl Analysis for Echo {
    const THREAD_NAME: &'static str = "octessera-echo";
    type Job = u32;
    type Reading = u32;

    fn new(_tap: &'static SignalTap) -> Self {
        Self
    }

    fn run(&mut self, job: u32) -> u32 {
        job
    }
}

fn tap() -> &'static SignalTap {
    Box::leak(Box::new(SignalTap::new()))
}

#[test]
fn a_reading_comes_once_and_only_to_the_run_that_asked() {
    let mut analyzer = Analyzer::<Echo>::worker(tap());
    assert_eq!(analyzer.take(1), None);
    assert!(analyzer.try_submit(1, 7));
    analyzer.wait_idle();
    assert_eq!(analyzer.take(1), Some(7));
    assert_eq!(analyzer.take(1), None);
    assert!(analyzer.try_submit(1, 8));
    analyzer.wait_idle();
    assert_eq!(analyzer.take(2), None);
}

#[test]
fn dropping_the_worker_does_not_wait_for_its_lock_and_the_worker_still_stops() {
    let handle = WorkerHandle::<Echo>::spawn(tap());
    let shared = Arc::clone(&handle.shared);
    let held = shared.lock();
    drop(handle);
    drop(held);

    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while Arc::strong_count(&shared) > 1 {
        assert!(Instant::now() < deadline, "the worker did not stop");
        std::thread::sleep(Duration::from_millis(5));
    }
}
