use super::*;
use crossbeam_channel::bounded;
use realtime_engine::synth::{
    default_synth_config, prepare_audio_config, prepare_momentary_fx_start_with_epoch,
    prepare_momentary_fx_update, InstrumentSlotConfig, InstrumentsConfig, MomentaryFxTarget,
    SampleBankConfig, SampleBankParamId, SampleBuffer, SynthParamId,
    DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES, DEFAULT_PAN_POSITIONS, MAX_CONTROL_EVENTS_PER_CALLBACK,
};
use serde_json::json;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::mpsc;
use std::time::Instant;

fn poll_shutdown(
    shutdown_rx: &crossbeam_channel::Receiver<SourceShutdownEnvelope>,
) -> Option<SourceShutdownEnvelope> {
    loop {
        match shutdown_rx.try_recv() {
            Ok(envelope) => return Some(envelope),
            Err(crossbeam_channel::TryRecvError::Disconnected) => return None,
            Err(crossbeam_channel::TryRecvError::Empty) => {
                std::thread::sleep(std::time::Duration::from_millis(1))
            }
        }
    }
}

impl EngineSource {
    fn with_test_retirement_receiver(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
    ) -> (Self, crossbeam_channel::Receiver<RetiredAudioItem>) {
        let (retired_tx, retired_rx) = bounded(RETIREMENT_QUEUE_CAPACITY);
        let (shutdown_tx, shutdown_rx) = bounded::<SourceShutdownEnvelope>(1);
        std::thread::spawn(move || {
            if let Some(envelope) = poll_shutdown(&shutdown_rx) {
                envelope.backlog.drain();
            }
        });
        (
            Self::with_retirement_sender(
                control_rx,
                sample_rate,
                audio_render_quantum_frames(DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES),
                None,
                retired_tx,
                shutdown_tx,
                AutoStartLoads::RASPBERRY_LATENCY,
            ),
            retired_rx,
        )
    }

    #[cfg(feature = "routing-tree-executor")]
    fn with_routing_tree_test_retirement_receiver(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        block_frames: usize,
    ) -> (Self, crossbeam_channel::Receiver<RetiredAudioItem>) {
        let mut engine = Box::new(SynthEngine::new(sample_rate));
        let (lifecycle, mut runtime) =
            SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, block_frames)
                .expect("routing-tree runtime");
        runtime.set_deadline_for_test(std::time::Duration::from_secs(1));
        let (retired_tx, retired_rx) = bounded(RETIREMENT_QUEUE_CAPACITY);
        let reaper_retired_rx = retired_rx.clone();
        let (shutdown_tx, shutdown_rx) = bounded::<SourceShutdownEnvelope>(1);
        std::thread::spawn(move || {
            if let Some(envelope) = poll_shutdown(&shutdown_rx) {
                while let Ok(item) = reaper_retired_rx.try_recv() {
                    drop(item);
                }
                envelope.backlog.drain();
                if let Some(retirement) = envelope.retirement {
                    let _ = lifecycle.shutdown(retirement);
                } else {
                    let _ = lifecycle.shutdown_after_runtime_drop();
                }
            }
        });
        (
            Self::with_engine(
                control_rx,
                sample_rate,
                block_frames,
                None,
                engine,
                EngineSourceWorkerState::routing_tree(runtime),
                SourceRetirementChannels {
                    retired_tx,
                    shutdown_tx,
                },
            ),
            retired_rx,
        )
    }
}

thread_local! {
    static COUNT_ALLOCATIONS: Cell<bool> = const { Cell::new(false) };
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    static DEALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = System.alloc(layout);
        count_allocation();
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        COUNT_ALLOCATIONS.with(|enabled| {
            if enabled.get() {
                DEALLOCATIONS.with(|deallocations| deallocations.set(deallocations.get() + 1));
            }
        });
        System.dealloc(pointer, layout);
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let pointer = System.realloc(pointer, layout, new_size);
        count_allocation();
        count_deallocation();
        pointer
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn count_allocation() {
    COUNT_ALLOCATIONS.with(|enabled| {
        if enabled.get() {
            ALLOCATIONS.with(|allocations| allocations.set(allocations.get() + 1));
        }
    });
}

fn count_deallocation() {
    COUNT_ALLOCATIONS.with(|enabled| {
        if enabled.get() {
            DEALLOCATIONS.with(|deallocations| deallocations.set(deallocations.get() + 1));
        }
    });
}

fn allocations_and_deallocations<F: FnOnce()>(operation: F) -> (usize, usize) {
    ALLOCATIONS.with(|allocations| allocations.set(0));
    DEALLOCATIONS.with(|deallocations| deallocations.set(0));
    COUNT_ALLOCATIONS.with(|enabled| enabled.set(true));
    operation();
    COUNT_ALLOCATIONS.with(|enabled| enabled.set(false));
    (ALLOCATIONS.with(Cell::get), DEALLOCATIONS.with(Cell::get))
}

#[test]
fn realloc_activity_counts_allocation_and_deallocation_effects() {
    let (allocations, deallocations) = allocations_and_deallocations(|| {
        let mut values = Vec::<u8>::with_capacity(1);
        values.reserve_exact(64);
        drop(values);
    });

    assert!(allocations >= 2);
    assert!(deallocations >= 1);
}

#[test]
fn idle_source_refills_with_silence() {
    let (_tx, rx) = event_queue();
    let mut source = EngineSource::new(rx, 44_100, AutoStartLoads::RASPBERRY_LATENCY);

    for _ in 0..128 {
        assert_eq!(source.next(), Some(0.0));
    }
}

#[test]
fn note_on_after_idle_renders_audio() {
    let (tx, rx) = event_queue();
    let mut source = EngineSource::new(rx, 44_100, AutoStartLoads::RASPBERRY_LATENCY);
    for _ in 0..64 {
        assert_eq!(source.next(), Some(0.0));
    }

    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 1_000,
        at: None,
    })
    .unwrap();

    let mut saw_audio = false;
    for _ in 0..4096 {
        if source.next().unwrap_or(0.0).abs() > f32::EPSILON {
            saw_audio = true;
            break;
        }
    }
    assert!(saw_audio);
}

#[test]
fn an_output_underrun_reaches_cpu_guard_without_allocating() {
    let (_tx, rx) = event_queue();
    let mut source = EngineSource::new(rx, 44_100, AutoStartLoads::RASPBERRY_LATENCY);
    let (allocations, deallocations) = allocations_and_deallocations(|| {
        source.begin_output_callback(true);
    });
    assert_eq!((allocations, deallocations), (0, 0));
    assert_eq!(source.engine.audio_load_status().audio_misses, 1);
}

#[test]
fn all_notes_off_event_clears_engine_voices() {
    let (tx, rx) = event_queue();
    let mut source = EngineSource::new(rx, 44_100, AutoStartLoads::RASPBERRY_LATENCY);
    source.engine.note_on(0, 60, 100, 1_000);
    source
        .engine
        .preview_sample(realtime_engine::synth::SampleBuffer {
            samples: vec![0.25; 256].into_boxed_slice().into(),
            channels: 1,
            sample_rate: 44_100,
        });
    tx.send(EngineEvent::AllNotesOff).unwrap();

    for _ in 0..20_000 {
        let _ = source.next();
    }

    let snapshot = source.engine.profile_snapshot();
    assert_eq!(snapshot.active_synth_voices, 0);
    assert_eq!(snapshot.active_preview_sample_voices, 0);
}

#[test]
fn control_drain_has_a_fixed_per_block_budget() {
    let (tx, rx) = event_queue();
    for note in 0..(MAX_CONTROL_EVENTS_PER_CALLBACK + 11) {
        tx.send(EngineEvent::NoteOn {
            instrument_slot: 0,
            note: (note % 128) as u8,
            velocity: 96,
            duration_ms: 100,
            at: None,
        })
        .unwrap();
    }
    let mut source = EngineSource::new(rx, 44_100, AutoStartLoads::RASPBERRY_LATENCY);
    let drained = source.drain_control_events();
    assert_eq!(
        drained.control_events,
        MAX_CONTROL_EVENTS_PER_CALLBACK as u64
    );
    assert!(source.control_rx.try_recv().is_ok());
}

#[test]
fn prepared_control_path_does_not_allocate_while_refilling() {
    let prepared = prepare_audio_config(
        InstrumentsConfig {
            instruments: Vec::new(),
            mixer: None,
            pan_positions: DEFAULT_PAN_POSITIONS,
            master_volume: 100.0,
        },
        Some(vec![SampleBankConfig::default()]),
        None,
        44_100,
    );
    let prepared_again = prepared.clone();
    let (tx, rx) = event_queue();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: prepared,
    })
    .unwrap();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: prepared_again,
    })
    .unwrap();
    let mut source = EngineSource::new(rx, 44_100, AutoStartLoads::RASPBERRY_LATENCY);
    let (allocation_count, deallocation_count) = allocations_and_deallocations(|| {
        for _ in 0..512 {
            let _ = source.next();
        }
    });
    assert_eq!(allocation_count, 0);
    assert_eq!(deallocation_count, 0);
}

#[test]
fn mixed_lifecycle_callback_path_does_not_allocate_or_drop_heap_state() {
    let (tx, rx) = event_queue();
    let mut source = EngineSource::new(rx, 44_100, AutoStartLoads::RASPBERRY_LATENCY);
    for _ in 0..512 {
        let _ = source.next();
    }
    let config = prepare_audio_config(
        InstrumentsConfig {
            instruments: vec![InstrumentSlotConfig {
                fm: None,
                pluck: None,
                drum: None,
                kind: "synth".into(),
                synth: default_synth_config(),
                mixer: None,
                vibrato: Default::default(),
                voicing: Default::default(),
            }],
            mixer: None,
            pan_positions: DEFAULT_PAN_POSITIONS,
            master_volume: 100.0,
        },
        Some(vec![SampleBankConfig::default()]),
        None,
        44_100,
    );
    let replacement = config.clone();
    let preview = SampleBuffer {
        samples: vec![0.25; 256].into_boxed_slice().into(),
        channels: 1,
        sample_rate: 44_100,
    };
    let momentary_start = prepare_momentary_fx_start_with_epoch(
        "filter".into(),
        0,
        "filter_sweep".into(),
        BTreeMap::from([
            ("sweepInMs".into(), json!(1.0)),
            ("sweepOutMs".into(), json!(1.0)),
        ]),
        MomentaryFxTarget::Global,
        44_100,
    )
    .unwrap();
    let momentary_update = BTreeMap::from([("sweepOutMs".into(), json!(1.0))]);
    let (report_tx, report_rx) = mpsc::sync_channel(1);
    let probe_event = EngineEvent::ProbeMark {
        sent_at: Instant::now(),
        report_tx,
    };
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 10_000,
        at: None,
    })
    .unwrap();
    tx.send(EngineEvent::PreviewSample {
        instrument_slot: 0,
        generation: 0,
        buffer: preview,
        velocity: 100,
    })
    .unwrap();
    tx.send(EngineEvent::PreparedMomentaryFxStart {
        config: momentary_start,
    })
    .unwrap();
    let momentary_update =
        prepare_momentary_fx_update(0, "filter_sweep".into(), momentary_update, 44_100).unwrap();
    tx.send(EngineEvent::MomentaryFxUpdate(momentary_update))
        .unwrap();
    tx.send(EngineEvent::SetSynthParam {
        instrument_slot: 0,
        generation: 0,
        param: SynthParamId::AmpGainPct,
        value: 90.0,
    })
    .unwrap();
    tx.send(EngineEvent::SetSampleBankParam {
        instrument_slot: 0,
        generation: 0,
        param: SampleBankParamId::AmpGainPct,
        value: 90.0,
    })
    .unwrap();
    tx.send(probe_event).unwrap();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: replacement,
    })
    .unwrap();
    tx.send(EngineEvent::MomentaryFxStop { epoch: 0 }).unwrap();
    tx.send(EngineEvent::AllNotesOff).unwrap();

    let (allocation_count, deallocation_count) = allocations_and_deallocations(|| {
        for _ in 0..1024 {
            let _ = source.next();
        }
    });

    assert_eq!(allocation_count, 0);
    assert_eq!(deallocation_count, 0);
    let _ = report_rx.recv().unwrap();
}

mod retirement_tests;

mod prepared_instrument_owner_tests;

mod voice_note_on_memory_tests;

#[cfg(feature = "routing-tree-executor")]
mod shutdown_handoff_tests;

mod retirement_storage_tests;

#[cfg(feature = "routing-tree-executor")]
mod persistent_tests;

mod barrier_tests;

#[cfg(feature = "routing-tree-executor")]
mod persistent_profile_tests;

#[cfg(feature = "routing-tree-executor")]
mod persistent_terminal_tests;

#[cfg(feature = "routing-tree-executor")]
mod persistent_output_integration_tests;

mod pcm_mirror_integration_tests;

mod signal_tap_integration_tests;

#[cfg(feature = "routing-tree-executor")]
#[test]
fn routing_tree_constructor_rejects_invalid_frames_before_setup() {
    for block_frames in [31, 2049] {
        let reaper_spawn_failure = source_worker_reaper::fail_next_reaper_spawn_for_test();
        let (_tx, rx) = event_queue();
        let result = EngineSource::with_routing_tree_persistent_workers(
            rx,
            44_100,
            block_frames,
            None,
            AutoStartLoads::RASPBERRY_LATENCY,
        );
        assert!(matches!(
            result,
            Err(SourceWorkerSetupError::InvalidBlockFrames {
                requested,
                min: MIN_BLOCK_FRAMES,
                max: MAX_BLOCK_FRAMES,
            }) if requested == block_frames
        ));
        assert_eq!(reaper_spawn_failure.attempts_for_test(), 0);
    }
}

#[cfg(feature = "routing-tree-executor")]
mod exact_frames_tests;

mod block_configuration_tests;

mod offline_load_tests;
mod timed_chord_glide_tests;
mod timed_event_tests;

#[cfg(feature = "routing-tree-executor")]
mod routing_tree_tests;

#[cfg(feature = "routing-tree-executor")]
mod routing_tree_status_tests;

#[cfg(feature = "routing-tree-executor")]
mod routing_tree_parity_tests;

#[cfg(feature = "routing-tree-executor")]
mod routing_tree_recovery_tests;

#[cfg(feature = "routing-tree-executor")]
mod routing_tree_factory_tests;

#[cfg(feature = "routing-tree-executor")]
mod routing_tree_control_tests;
