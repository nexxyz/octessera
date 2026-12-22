//! Status reports while the routing workers miss their deadline, recover or fail.
use super::*;
use realtime_engine::synth::{prepare_fx_bus_slot, SourceWorkerHealth};

/// Once the paused workers have answered, recovery re-primes in a few blocks, each of which waits
/// for the quantum it dispatched.
const RECOVERY_BLOCKS: usize = 64;

/// A missed quantum reports at once even while a status waits for its controls' fresh block, so
/// the load meter keeps moving when the workers miss block after block; the waiting status still
/// follows the first fresh block.
#[test]
fn routing_tree_status_reports_a_deadline_miss_at_once_and_the_deferred_status_after_recovery() {
    let (tx, mut source, shutdown, _load_tx, load_rx) = routing_source();
    let expired = expired_report();
    source.last_load_report = expired;
    tx.send(note_on(60)).unwrap();
    force_deadline_miss(&mut source);
    let missed: Vec<_> = std::iter::from_fn(|| load_rx.try_recv().ok()).collect();
    assert_eq!(missed.len(), 1);
    assert_eq!(missed[0].deadline_misses, 1);
    assert_eq!(missed[0].audio_misses, 1);
    assert!(missed[0].missed_quantum_flash);
    assert!(source.pending_load_status_after_fresh);
    assert!(source.last_load_report > expired);

    recover_routing_source(&mut source);
    assert!(!source.pending_load_status_after_fresh);
    let statuses: Vec<_> = std::iter::from_fn(|| load_rx.try_recv().ok()).collect();
    assert_eq!(statuses.len(), 1);
    assert_eq!(statuses[0].deadline_recoveries, 1);

    drop(source);
    assert_eq!(shutdown.shutdown().joined_workers, 2);
}

#[test]
fn routing_tree_status_does_not_publish_deferred_evidence_after_fatal() {
    let (tx, mut source, shutdown, _load_tx, load_rx) = routing_source();
    force_deadline_miss(&mut source);
    recover_routing_source(&mut source);
    while load_rx.try_recv().is_ok() {}
    assert!(!source.pending_load_status_after_fresh);

    let expired = expired_report();
    source.last_load_report = expired;
    tx.send(note_on(62)).unwrap();
    tx.send(EngineEvent::SetPreparedFxBusSlot {
        bus_index: 0,
        slot_index: 0,
        generation: 0,
        config: prepare_fx_bus_slot("reverb".into(), BTreeMap::new(), RATE),
    })
    .unwrap();
    block(&mut source);

    assert_eq!(
        source.source_worker_health(),
        SourceWorkerHealth::CompletionFailed
    );
    assert!(source.pending_load_status_after_fresh);
    assert_eq!(source.last_load_report, expired);
    assert!(load_rx.try_recv().is_err());

    drop(source);
    assert_eq!(shutdown.shutdown().joined_workers, 2);
}

fn runtime(source: &mut EngineSource) -> &mut realtime_engine::synth::SourceWorkerRuntime {
    &mut source
        .worker_state
        .worker
        .as_mut()
        .expect("routing-tree worker")
        .runtime
}

/// Waits until both workers have answered the quantum they hold.
fn wait_for_worker_completions(source: &mut EngineSource) {
    let completion_deadline = Instant::now() + Duration::from_secs(1);
    while !runtime(source)
        .completion_states_for_test()
        .iter()
        .all(|is_complete| *is_complete)
    {
        assert!(
            Instant::now() < completion_deadline,
            "routing workers did not complete"
        );
        std::thread::yield_now();
    }
}

fn force_deadline_miss(source: &mut EngineSource) {
    wait_for_worker_completions(source);
    {
        let runtime = runtime(source);
        runtime.set_pause_for_parity_for_test(0, true);
        runtime.set_pause_for_parity_for_test(1, true);
        runtime.set_deadline_for_test(Duration::from_secs(1));
    }
    block(source);
    for parity in 0..2 {
        assert!(
            runtime(source).wait_until_paused_for_test(parity, Duration::from_secs(1)),
            "routing worker {parity} did not take the dispatched quantum"
        );
    }
    runtime(source).set_deadline_for_test(Duration::ZERO);
    block(source);
    assert_eq!(
        source.source_worker_health(),
        SourceWorkerHealth::DeadlineMiss
    );
}

fn recover_routing_source(source: &mut EngineSource) {
    {
        let runtime = runtime(source);
        runtime.set_pause_for_parity_for_test(0, false);
        runtime.set_pause_for_parity_for_test(1, false);
        runtime.set_deadline_for_test(Duration::from_secs(1));
    }
    wait_for_worker_completions(source);
    for _ in 0..RECOVERY_BLOCKS {
        if source.source_worker_health() == SourceWorkerHealth::Healthy
            && !source.pending_load_status_after_fresh
        {
            return;
        }
        block(source);
    }
    panic!("routing source did not recover within {RECOVERY_BLOCKS} blocks");
}
