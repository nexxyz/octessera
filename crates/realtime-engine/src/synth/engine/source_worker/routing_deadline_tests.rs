use super::super::source_worker_load::SourceWorkerLoad;
use super::super::*;
use crate::test_hang_guard::TEST_HANG_GUARD;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

fn start_runtime(sample_rate: u32) -> (SynthEngine, SourceWorkerLifecycle, SourceWorkerRuntime) {
    let mut engine = SynthEngine::new(sample_rate);
    let (lifecycle, runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, 256)
            .expect("routing-tree runtime");
    (engine, lifecycle, runtime)
}

fn shutdown(lifecycle: SourceWorkerLifecycle, runtime: SourceWorkerRuntime) {
    drop(runtime);
    assert_eq!(lifecycle.shutdown().joined_workers, 2);
}

#[test]
fn routing_tree_deadline_formula_is_exact_for_supported_rates_and_frames() {
    for sample_rate in [44_100, 48_000] {
        let (_engine, lifecycle, runtime) = start_runtime(sample_rate);
        assert_eq!(runtime.routing_absolute_deadline_for_test(), None);
        for frames in [64, 128, 256] {
            let expected = Duration::from_secs_f64(frames as f64 / sample_rate as f64 * 0.85);
            assert_eq!(runtime.routing_tree_deadline_for_test(frames), expected);
        }
        shutdown(lifecycle, runtime);
    }
}

#[test]
fn routing_tree_deadline_override_is_authoritative() {
    let (_engine, lifecycle, mut runtime) = start_runtime(48_000);
    runtime.set_deadline_for_test(Duration::ZERO);
    assert_eq!(runtime.routing_tree_deadline_for_test(128), Duration::ZERO);
    runtime.set_deadline_for_test(TEST_HANG_GUARD);
    assert_eq!(runtime.routing_tree_deadline_for_test(128), TEST_HANG_GUARD);
    shutdown(lifecycle, runtime);
}

#[test]
fn routing_tree_deadline_is_anchored_at_dispatch_and_not_extended_at_collect() {
    let (mut engine, lifecycle, mut runtime) = start_runtime(48_000);
    let budget = Duration::from_millis(40);
    runtime.set_deadline_for_test(budget);
    runtime.set_pause_for_parity_for_test(0, true);
    let before_dispatch = Instant::now();
    assert!(runtime.dispatch_routing_tree_for_test(&engine, 128, engine.sample_clock));
    assert!(runtime.wait_until_paused_for_test(0, TEST_HANG_GUARD));
    let after_dispatch = Instant::now();
    let deadline = runtime
        .routing_absolute_deadline_for_test()
        .expect("routing-tree deadline");
    assert!(deadline >= before_dispatch + budget);
    assert!(deadline <= after_dispatch + budget);

    thread::sleep(Duration::from_millis(80));
    runtime.set_deadline_for_test(TEST_HANG_GUARD);
    let collect_started = Instant::now();
    let collected = runtime.collect_wait_for_test(&mut engine);
    let waited = collect_started.elapsed();
    runtime.set_pause_for_parity_for_test(0, false);
    assert!(!collected);
    assert!(
        waited < TEST_HANG_GUARD,
        "the collect waited by a deadline of its own"
    );
    assert_eq!(runtime.health(), SourceWorkerHealth::DeadlineMiss);
    assert_eq!(runtime.routing_absolute_deadline_for_test(), None);

    shutdown(lifecycle, runtime);
}

#[test]
fn routing_tree_deadline_clears_after_successful_collect() {
    let (mut engine, lifecycle, mut runtime) = start_runtime(48_000);
    runtime.set_deadline_for_test(TEST_HANG_GUARD);
    assert!(runtime.dispatch_routing_tree_for_test(&engine, 128, engine.sample_clock));
    assert!(runtime.routing_absolute_deadline_for_test().is_some());
    assert!(runtime.collect_wait_for_test(&mut engine));
    assert_eq!(runtime.routing_absolute_deadline_for_test(), None);
    shutdown(lifecycle, runtime);
}

#[test]
fn routing_tree_deadline_clears_after_recovery() {
    let (mut engine, lifecycle, mut runtime) = start_runtime(48_000);
    runtime.set_deadline_for_test(Duration::ZERO);
    runtime.set_pause_for_parity_for_test(0, true);
    assert!(runtime.dispatch_routing_tree_for_test(&engine, 128, engine.sample_clock));
    assert!(runtime.wait_until_paused_for_test(0, TEST_HANG_GUARD));
    assert!(!runtime.collect_wait_for_test(&mut engine));
    assert_eq!(runtime.routing_absolute_deadline_for_test(), None);

    runtime.set_pause_for_parity_for_test(0, false);
    runtime.set_deadline_for_test(TEST_HANG_GUARD);
    let recovery_deadline = Instant::now() + TEST_HANG_GUARD;
    while !runtime.collect_wait_for_test(&mut engine) {
        assert!(Instant::now() < recovery_deadline);
        thread::yield_now();
    }
    assert_eq!(runtime.routing_absolute_deadline_for_test(), None);
    shutdown(lifecycle, runtime);
}

#[test]
fn routing_tree_deadline_clears_after_fatal_collect() {
    let (mut engine, lifecycle, mut runtime) = start_runtime(48_000);
    lifecycle.set_panic_on_job_for_test(0);
    runtime.set_deadline_for_test(TEST_HANG_GUARD);
    assert!(runtime.dispatch_routing_tree_for_test(&engine, 128, engine.sample_clock));
    assert!(runtime.routing_absolute_deadline_for_test().is_some());
    assert!(!runtime.collect_wait_for_test(&mut engine));
    assert_eq!(runtime.health(), SourceWorkerHealth::WorkerExited);
    assert_eq!(runtime.routing_absolute_deadline_for_test(), None);
    shutdown(lifecycle, runtime);
}

#[test]
fn a_failed_worker_drops_the_stale_worker_load_cpu_guard_follows() {
    let (mut engine, lifecycle, mut runtime) = start_runtime(48_000);
    engine.observe_worker_utilization(990_000);
    lifecycle.set_panic_on_job_for_test(0);
    runtime.set_deadline_for_test(TEST_HANG_GUARD);
    assert!(runtime.dispatch_routing_tree_for_test(&engine, 128, engine.sample_clock));
    assert!(!runtime.collect_wait_for_test(&mut engine));
    assert_eq!(engine.audio_load_status().worker_utilization, Some(0.99));

    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let disposition = engine.render_interleaved_block_with_source_runtime(
        &mut runtime,
        128,
        &mut left,
        &mut right,
        &mut out,
    );
    assert_eq!(disposition, SourceWorkerRenderDisposition::Fatal);
    assert_eq!(engine.audio_load_status().worker_utilization, None);
    shutdown(lifecycle, runtime);
}

#[test]
fn the_reported_load_keeps_a_slow_worker_one_when_worker_zero_answers_last() {
    let (mut engine, lifecycle, mut runtime) = start_runtime(48_000);
    let delay = Duration::from_millis(500);
    runtime.set_deadline_for_test(TEST_HANG_GUARD);
    runtime.test_controls[1]
        .render_delay_ms
        .store(delay.as_millis() as u64, Ordering::Release);
    runtime.set_pause_for_parity_for_test(0, true);
    assert!(runtime.dispatch_routing_tree_for_test(&engine, 128, engine.sample_clock));
    let answered_by = Instant::now() + TEST_HANG_GUARD;
    while runtime.in_flight_mask != 1 {
        assert!(Instant::now() < answered_by);
        runtime.accept_available_completions();
        thread::yield_now();
    }
    runtime.set_pause_for_parity_for_test(0, false);
    assert!(runtime.collect_wait_for_test(&mut engine));

    let slow_worker_alone =
        SourceWorkerLoad::new(128, 48_000).observe_quantum([0, delay.as_nanos() as u64]);
    let reported = engine
        .audio_load_status()
        .worker_utilization
        .expect("the workers' load");
    assert!(reported >= slow_worker_alone as f32 / 1_000_000.0);
    shutdown(lifecycle, runtime);
}

#[test]
fn a_completion_of_another_quantum_ends_the_workers() {
    let (mut engine, lifecycle, mut runtime) = start_runtime(48_000);
    runtime.set_deadline_for_test(TEST_HANG_GUARD);
    assert!(runtime.dispatch_routing_tree_for_test(&engine, 128, engine.sample_clock));
    let stamp = runtime.expected_stamp.as_mut().expect("dispatched quantum");
    stamp.quantum_sequence += 1;

    assert!(!runtime.collect_wait_for_test(&mut engine));

    assert_eq!(runtime.health(), SourceWorkerHealth::CompletionFailed);
    shutdown(lifecycle, runtime);
}
