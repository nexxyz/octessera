use super::*;
use crossbeam_channel::bounded;
use realtime_engine::synth::{
    default_synth_config, install_source_worker_shutdown_probe_for_test, prepare_audio_config,
    InstrumentSlotConfig, InstrumentsConfig, SampleBankConfig, SampleBuffer, SourceWorkerStartHook,
    DEFAULT_PAN_POSITIONS, INSTRUMENT_SLOT_COUNT,
};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

const RETIREMENT_FILL_COUNT: usize =
    RETIREMENT_QUEUE_CAPACITY + RETIREMENT_CONTROL_BACKLOG_CAPACITY;
const RETIREMENT_STORED_ITEM_COUNT: usize = RETIREMENT_FILL_COUNT + 1;
const TEST_SAMPLE_RATE: u32 = 44_100;

fn fail_schedule_parity_zero(parity: usize) -> Result<(), ()> {
    (parity != 0).then_some(()).ok_or(())
}

fn fail_schedule_parity_one(parity: usize) -> Result<(), ()> {
    (parity != 1).then_some(()).ok_or(())
}

fn shared_sample_engine() -> (SynthEngine, Arc<[f32]>) {
    let shared_samples: Arc<[f32]> = Arc::from(vec![0.25; 4_096]);
    let mut bank = SampleBankConfig::default();
    bank.slots[0].buffer = Some(SampleBuffer {
        samples: Arc::clone(&shared_samples),
        channels: 1,
        sample_rate: TEST_SAMPLE_RATE,
    });
    let config = prepare_audio_config(
        InstrumentsConfig {
            instruments: (0..INSTRUMENT_SLOT_COUNT)
                .map(|_| InstrumentSlotConfig {
                    fm: None,
                    pluck: None,
                    drum: None,
                    kind: "sampler".into(),
                    synth: default_synth_config(),
                    mixer: None,
                    vibrato: Default::default(),
                    voicing: Default::default(),
                })
                .collect(),
            mixer: None,
            pan_positions: DEFAULT_PAN_POSITIONS,
            master_volume: 100.0,
        },
        Some((0..INSTRUMENT_SLOT_COUNT).map(|_| bank.clone()).collect()),
        None,
        TEST_SAMPLE_RATE,
    );
    let mut engine = SynthEngine::new(TEST_SAMPLE_RATE);
    let _ = engine.apply_prepared_audio_config(config);
    engine.note_on(0, 36, 100, 10_000);
    (engine, shared_samples)
}

fn fill_retirement_storage_for_reaper(tx: &EngineEventSender, source: &mut EngineSource) {
    prime_pending_render_retirement(source);
    for index in 0..RETIREMENT_FILL_COUNT {
        tx.send(EngineEvent::SetPreparedAudioConfig {
            generation: index as u64 + 1,
            config: super::retirement_tests::full_sample_config(2.0),
        })
        .unwrap();
        assert_eq!(source.drain_control_events().control_events, 1);
    }
    let (allocation_count, deallocation_count) = allocations_and_deallocations(|| {
        source.refill();
    });
    assert_eq!((allocation_count, deallocation_count), (0, 0));
    assert!(!source.retirement.disconnected);
    assert_eq!(source.retired_backlog_len(), RETIREMENT_BACKLOG_CAPACITY);
}

fn prime_pending_render_retirement(source: &mut EngineSource) {
    prime_engine_pending_render_retirement(&mut source.engine);
}

fn prime_engine_pending_render_retirement(engine: &mut SynthEngine) {
    let _ = engine.apply_prepared_audio_config(super::retirement_tests::full_sample_config(1.0));
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        for _ in 0..super::retirement_tests::FULL_POOL_NOTES_PER_SLOT {
            engine.note_on(slot as u8, 36, 100, 10_000);
        }
    }
    engine.note_on(0, 36, 100, 10_000);
    assert!(!engine.pending_render_retired_is_empty());
}

fn held_inline_source() -> (
    EngineEventSender,
    EngineSource,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    JoinHandle<()>,
    Receiver<std::thread::ThreadId>,
) {
    let (tx, rx) = event_queue();
    let (retired_tx, shutdown_tx, hold_retired, reaper) =
        crate::source_worker_reaper::spawn_inline_reaper_for_test();
    let (drop_tx, drop_rx) = mpsc::channel();
    let mut source = EngineSource::with_engine(
        rx,
        TEST_SAMPLE_RATE,
        128,
        None,
        Box::new(SynthEngine::new(TEST_SAMPLE_RATE)),
        retired_tx,
        shutdown_tx,
    );
    source.set_retired_drop_probe(drop_tx);
    (tx, source, hold_retired, reaper, drop_rx)
}

fn held_persistent_source() -> (
    EngineEventSender,
    EngineSource,
    EngineSourceWorkerShutdownOwner,
    std::sync::Arc<std::sync::atomic::AtomicBool>,
    Receiver<std::thread::ThreadId>,
) {
    let mut engine = Box::new(SynthEngine::new(TEST_SAMPLE_RATE));
    prime_engine_pending_render_retirement(&mut engine);
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, 128).unwrap();
    runtime.set_deadline_for_test(Duration::from_secs(1));
    let (retired_tx, retired_rx) = bounded(RETIREMENT_QUEUE_CAPACITY);
    let hold = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (shutdown_tx, shutdown_owner) = crate::source_worker_reaper::spawn_persistent_reaper(
        lifecycle,
        retired_rx,
        Some(Arc::clone(&hold)),
    )
    .unwrap_or_else(|_| panic!("persistent reaper"));
    let (tx, rx) = event_queue();
    let (drop_tx, drop_rx) = mpsc::channel();
    let mut source = EngineSource::with_engine(
        rx,
        TEST_SAMPLE_RATE,
        128,
        None,
        engine,
        retired_tx,
        shutdown_tx,
    );
    source.worker_runtime = Some(runtime);
    source.set_retired_drop_probe(drop_tx);
    (tx, source, shutdown_owner, hold, drop_rx)
}

fn assert_reaper_drops(
    drop_rx: Receiver<std::thread::ThreadId>,
    source_thread: std::thread::ThreadId,
    expected: usize,
) {
    let mut thread_ids = Vec::with_capacity(expected);
    for _ in 0..expected {
        thread_ids.push(
            drop_rx
                .try_recv()
                .expect("retired payload drop notification"),
        );
    }
    assert!(thread_ids
        .iter()
        .all(|thread_id| *thread_id != source_thread));
    assert!(thread_ids.windows(2).all(|ids| ids[0] == ids[1]));
}

#[test]
fn persistent_factory_worker_schedule_failure_joins_workers_without_reaper_or_owner_leak() {
    for (expected_parity, start_hook) in [
        (0, fail_schedule_parity_zero as SourceWorkerStartHook),
        (1, fail_schedule_parity_one as SourceWorkerStartHook),
    ] {
        for _ in 0..100 {
            let (result_tx, result_rx) = mpsc::sync_channel(1);
            let construction = thread::spawn(move || {
                let construction_thread = thread::current().id();
                let (probe_tx, probe_rx) = bounded(1);
                let _probe_guard = install_source_worker_shutdown_probe_for_test(probe_tx);
                let reaper_spawn_failure =
                    crate::source_worker_reaper::fail_next_reaper_spawn_for_test();
                let (engine, shared_samples) = shared_sample_engine();
                assert_eq!(engine.profile_snapshot().active_sample_voices, 1);
                let sample_weak = Arc::downgrade(&shared_samples);
                let (_control_tx, control_rx) = event_queue();
                let factory = EngineSource::with_routing_tree_workers_on_engine(
                    control_rx,
                    TEST_SAMPLE_RATE,
                    128,
                    None,
                    Box::new(engine),
                    Some(start_hook),
                );
                let error = match factory {
                    Ok((_source, _shutdown)) => {
                        panic!("worker schedule failure was not injected")
                    }
                    Err(error) => error,
                };
                let (shutdown, shutdown_thread) =
                    probe_rx.try_recv().expect("worker schedule cleanup report");
                drop(shared_samples);
                let sample_destroyed_on_construction_thread = sample_weak.upgrade().is_none();
                result_tx
                    .send((
                        construction_thread,
                        error,
                        shutdown,
                        shutdown_thread,
                        sample_destroyed_on_construction_thread,
                        reaper_spawn_failure.attempts_for_test(),
                    ))
                    .unwrap();
            });
            let (
                construction_thread,
                error,
                shutdown,
                shutdown_thread,
                sample_destroyed_on_construction_thread,
                reaper_spawn_attempts,
            ) = {
                construction.join().unwrap();
                result_rx
                    .try_recv()
                    .expect("worker schedule failure must return")
            };

            assert_eq!(
                error,
                realtime_engine::synth::SourceWorkerSetupError::WorkerSchedulingUnavailable {
                    parity: expected_parity
                }
            );
            assert_eq!(shutdown_thread, construction_thread);
            assert_eq!(shutdown.joined_workers, 2);
            assert_eq!(shutdown.destroyed_owner_count, 0);
            assert!(sample_destroyed_on_construction_thread);
            assert_eq!(reaper_spawn_attempts, 0);
        }
    }
}

/// The items reach the ring after the reaper last looked at it, so only its last drain is left.
#[test]
fn the_last_drain_frees_what_the_source_retired_just_before_it_dropped() {
    let (_tx, rx) = event_queue();
    let (retired_tx, retired_rx) = bounded(RETIREMENT_QUEUE_CAPACITY);
    let (shutdown_tx, shutdown_rx) = bounded(1);
    let (drop_tx, drop_rx) = mpsc::channel();
    let mut source = EngineSource::with_engine(
        rx,
        TEST_SAMPLE_RATE,
        128,
        None,
        Box::new(SynthEngine::new(TEST_SAMPLE_RATE)),
        retired_tx,
        shutdown_tx,
    );
    source.set_retired_drop_probe(drop_tx);
    for _ in 0..RETIREMENT_QUEUE_CAPACITY {
        source.retirement.retire_event(EngineEvent::AllNotesOff);
    }
    assert_eq!(source.retired_backlog_len(), 0);
    drop(source);
    let source_state = shutdown_rx.try_recv().expect("handed over source state");
    assert!(drop_rx.try_recv().is_err());

    source_state.free_after(retired_rx);

    assert_eq!(drop_rx.try_iter().count(), RETIREMENT_QUEUE_CAPACITY);
}

#[test]
fn inline_backlog_handoff_destroys_all_callback_payloads_on_reaper() {
    let (tx, mut source, hold_retired, reaper, drop_rx) = held_inline_source();
    fill_retirement_storage_for_reaper(&tx, &mut source);
    assert_eq!(
        source
            .retired_backlog_items()
            .filter(|item| item._drop_probe.is_some())
            .count(),
        RETIREMENT_BACKLOG_CAPACITY
    );
    let source_thread = std::thread::current().id();
    let (allocation_count, deallocation_count) = allocations_and_deallocations(|| {
        source.handoff_shutdown_for_test();
    });
    assert_eq!((allocation_count, deallocation_count), (0, 0));
    drop(source);
    hold_retired.store(false, std::sync::atomic::Ordering::Release);
    reaper.join().unwrap();
    assert_reaper_drops(drop_rx, source_thread, RETIREMENT_STORED_ITEM_COUNT);
}

#[test]
fn persistent_healthy_backlog_handoff_destroys_all_callback_payloads_on_reaper() {
    let (tx, mut source, shutdown, hold_retired, drop_rx) = held_persistent_source();
    fill_retirement_storage_for_reaper(&tx, &mut source);
    let source_thread = std::thread::current().id();
    let (allocation_count, deallocation_count) = allocations_and_deallocations(|| {
        source.handoff_shutdown_for_test();
    });
    assert_eq!((allocation_count, deallocation_count), (0, 0));
    drop(source);
    hold_retired.store(false, std::sync::atomic::Ordering::Release);
    let result = shutdown.shutdown();
    assert_eq!(result.joined_workers, 2);
    assert_reaper_drops(drop_rx, source_thread, RETIREMENT_STORED_ITEM_COUNT);
}

#[test]
fn inline_source_owned_state_drops_on_reaper() {
    let (tx, mut source, hold_retired, reaper, _drop_rx) = held_inline_source();
    let (source_drop_tx, source_drop_rx) = mpsc::channel();
    source.set_source_owned_drop_probe(source_drop_tx);
    tx.send(EngineEvent::PreviewSample {
        instrument_slot: 0,
        generation: 1,
        buffer: SampleBuffer {
            samples: Arc::from(vec![0.25; 128]),
            channels: 1,
            sample_rate: TEST_SAMPLE_RATE,
        },
        velocity: 100,
    })
    .unwrap();
    let source_thread = thread::current().id();
    drop(tx);
    let (allocation_count, deallocation_count) = allocations_and_deallocations(|| drop(source));
    assert_eq!((allocation_count, deallocation_count), (0, 0));
    hold_retired.store(false, std::sync::atomic::Ordering::Release);
    reaper.join().unwrap();
    assert_ne!(
        source_drop_rx
            .try_recv()
            .expect("source-owned state drop notification"),
        source_thread
    );
}

#[cfg(feature = "routing-tree-executor")]
#[test]
fn routing_tree_source_drop_has_no_source_thread_deallocation() {
    let (_tx, rx) = event_queue();
    let (source, shutdown) = EngineSource::with_routing_tree_persistent_workers(
        rx,
        TEST_SAMPLE_RATE,
        128,
        None,
        AutoStartLoads::RASPBERRY_LATENCY,
    )
    .expect("routing-tree runtime");
    let (allocation_count, deallocation_count) = allocations_and_deallocations(|| drop(source));
    assert_eq!((allocation_count, deallocation_count), (0, 0));
    assert_eq!(shutdown.shutdown().joined_workers, 2);
}
