use super::*;
use realtime_engine::synth::{
    default_synth_config, prepare_audio_config, prepare_fx_bus_slot, prepare_global_fx_slot,
    FxBusConfig, FxBusSlotConfig, InstrumentSlotConfig, InstrumentsConfig, MasterFxConfig,
    MixerConfig, PreparedAudioConfig, SampleBankConfig, SampleBuffer, INSTRUMENT_SLOT_COUNT,
    SAMPLE_VOICE_LANE_CAPACITY, SAMPLE_VOICE_RETIREMENT_CAPACITY,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

impl EngineSource {
    pub(super) fn retired_backlog_len(&self) -> usize {
        self.retired_backlog.as_ref().expect("retired backlog").len
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn retired_backlog_items(&self) -> impl Iterator<Item = &RetiredAudioItem> {
        self.retired_backlog
            .as_ref()
            .expect("retired backlog")
            .items
            .iter()
            .filter_map(Option::as_ref)
    }

    pub(super) fn set_retired_drop_probe(
        &mut self,
        drop_tx: std::sync::mpsc::Sender<std::thread::ThreadId>,
    ) {
        self.retired_drop_probe = Some(drop_tx);
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn set_source_owned_drop_probe(
        &mut self,
        drop_tx: std::sync::mpsc::Sender<std::thread::ThreadId>,
    ) {
        self.source_owned_drop_probe = Some(SourceOwnedDropProbe { drop_tx });
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn handoff_shutdown_for_test(&mut self) {
        self.handoff_shutdown();
    }
}

pub(super) fn warm_source(source: &mut EngineSource) {
    for _ in 0..512 {
        let _ = source.next();
    }
}

fn callback_memory_activity(source: &mut EngineSource) -> (usize, usize) {
    allocations_and_deallocations(|| {
        for _ in 0..256 {
            let _ = source.next();
        }
    })
}

pub(super) fn assert_no_callback_memory_activity(source: &mut EngineSource) {
    let (allocation_count, deallocation_count) = callback_memory_activity(source);
    assert_eq!(allocation_count, 0);
    assert_eq!(deallocation_count, 0);
}

pub(super) fn full_sample_config(value: f32) -> PreparedAudioConfig {
    prepare_audio_config(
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
                    voicing: realtime_engine::synth::VoicingConfig {
                        max_voices: FULL_POOL_NOTES_PER_SLOT as u8,
                        ..Default::default()
                    },
                })
                .collect(),
            mixer: None,
            pan_positions: DEFAULT_PAN_POSITIONS,
            master_volume: 100.0,
        },
        Some(
            (0..INSTRUMENT_SLOT_COUNT)
                .map(|_| sample_bank(value))
                .collect(),
        ),
        None,
        44_100,
    )
}

pub(super) fn sample_bank(value: f32) -> SampleBankConfig {
    let mut bank = SampleBankConfig::default();
    bank.slots[0].buffer = Some(SampleBuffer {
        samples: vec![value; 16_384].into(),
        channels: 1,
        sample_rate: 44_100,
    });
    bank
}

/// Notes per instrument that fill every sample lane between them.
pub(super) const FULL_POOL_NOTES_PER_SLOT: usize =
    SAMPLE_VOICE_LANE_CAPACITY / INSTRUMENT_SLOT_COUNT;

/// Every sample lane sounding, rendered offline so a slow block on a busy machine is no load for
/// CPU Guard and cuts none.
pub(super) fn full_sample_source() -> (
    EngineEventSender,
    EngineSource,
    crossbeam_channel::Receiver<RetiredAudioItem>,
) {
    let (tx, rx) = event_queue();
    let (mut source, retired_rx) = EngineSource::with_test_retirement_receiver(rx, 44_100);
    source.set_renders_offline();
    warm_source(&mut source);
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: full_sample_config(1.0),
    })
    .unwrap();
    source.refill();
    while let Ok(item) = retired_rx.try_recv() {
        drop(item);
    }
    source.idx = source.buf.len();
    for slot in 0..INSTRUMENT_SLOT_COUNT {
        for _ in 0..FULL_POOL_NOTES_PER_SLOT {
            tx.send(EngineEvent::NoteOn {
                instrument_slot: slot as u8,
                note: 36,
                velocity: 100,
                duration_ms: 10_000,
                at: None,
            })
            .unwrap();
        }
    }
    assert_no_callback_memory_activity(&mut source);
    assert_eq!(
        source.engine.profile_snapshot().active_sample_voices,
        SAMPLE_VOICE_LANE_CAPACITY
    );
    (tx, source, retired_rx)
}

/// Fills the emergency retirement slot, as an owner change does once retirement storage is full;
/// a Panic retires nothing, so it no longer can.
fn seed_emergency_retirement(source: &mut EngineSource) {
    source.emergency_retirement = Some(RetiredAudioItem {
        state: None,
        event: None,
        drop_probe: source
            .retired_drop_probe
            .clone()
            .map(|drop_tx| RetiredAudioDropProbe { drop_tx }),
    });
}

/// Renders the one quantum a Panic's fade takes, without draining any events.
fn render_through_cut(source: &mut EngineSource) {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    source.engine.render_interleaved_block(
        realtime_engine::synth::DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES,
        &mut left,
        &mut right,
        &mut out,
    );
}

pub(super) fn drop_retired_state_off_callback(state: RetiredAudioState) -> (usize, usize) {
    allocations_and_deallocations(|| drop(state))
}

#[test]
fn full_sample_lane_reuse_has_no_callback_memory_activity() {
    let (tx, mut source, retired_rx) = full_sample_source();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 10_000,
        at: None,
    })
    .unwrap();

    assert_no_callback_memory_activity(&mut source);
    let retired = receive_retired_state(&retired_rx);
    assert_eq!(drop_retired_state_off_callback(retired), (0, 0));
    assert_eq!(
        source.engine.profile_snapshot().active_sample_voices,
        SAMPLE_VOICE_LANE_CAPACITY
    );
}

#[test]
fn full_sample_bank_replacement_has_no_callback_memory_activity() {
    let (tx, mut source, retired_rx) = full_sample_source();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 1,
        config: full_sample_config(2.0),
    })
    .unwrap();

    assert_no_callback_memory_activity(&mut source);
    let retired = receive_retired_state(&retired_rx);
    let (allocations, deallocations) = drop_retired_state_off_callback(retired);
    assert_eq!(allocations, 0);
    assert!(deallocations > 0);
    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
}

#[test]
fn full_sample_all_notes_off_has_no_callback_memory_activity() {
    let (tx, mut source, retired_rx) = full_sample_source();
    tx.send(EngineEvent::AllNotesOff).unwrap();

    assert_no_callback_memory_activity(&mut source);
    assert!(retired_rx.try_recv().is_err());
    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
    let (teardown_allocations, teardown_deallocations) =
        allocations_and_deallocations(|| drop(source));
    assert_eq!((teardown_allocations, teardown_deallocations), (0, 0));
}

#[test]
fn emergency_retirement_slot_preserves_state_when_storage_is_full() {
    let (tx, mut source, _retired_rx) = full_sample_source();
    let (drop_tx, drop_rx) = std::sync::mpsc::channel();
    source.set_retired_drop_probe(drop_tx);
    for _ in 0..RETIREMENT_QUEUE_CAPACITY {
        source
            .retired_tx
            .try_send(RetiredAudioItem {
                state: None,
                event: None,
                #[cfg(test)]
                drop_probe: None,
            })
            .unwrap();
    }
    for _ in 0..RETIREMENT_BACKLOG_CAPACITY {
        source
            .retired_backlog
            .as_mut()
            .expect("retired backlog")
            .enqueue(RetiredAudioItem {
                state: None,
                event: None,
                #[cfg(test)]
                drop_probe: None,
            });
    }
    seed_emergency_retirement(&mut source);
    tx.send(EngineEvent::AllNotesOff).unwrap();
    assert_no_callback_memory_activity(&mut source);
    assert!(source.emergency_retirement.is_some());
    let source_thread = std::thread::current().id();
    drop(source);
    let drop_thread = drop_rx
        .recv()
        .expect("emergency retirement drop notification");
    assert_ne!(drop_thread, source_thread);
}

#[test]
fn blocked_emergency_coalesces_panic_and_suppresses_note_on() {
    let (tx, mut source, retired_rx) = full_sample_source();
    for _ in 0..RETIREMENT_QUEUE_CAPACITY {
        source
            .retired_tx
            .try_send(RetiredAudioItem {
                state: None,
                event: None,
                #[cfg(test)]
                drop_probe: None,
            })
            .unwrap();
    }
    for _ in 0..RETIREMENT_BACKLOG_CAPACITY {
        source
            .retired_backlog
            .as_mut()
            .expect("retired backlog")
            .enqueue(RetiredAudioItem {
                state: None,
                event: None,
                #[cfg(test)]
                drop_probe: None,
            });
    }
    drop(retired_rx);
    seed_emergency_retirement(&mut source);
    tx.send(EngineEvent::AllNotesOff).unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 10_000,
        at: None,
    })
    .unwrap();
    tx.send(EngineEvent::AllNotesOff).unwrap();

    assert_no_callback_memory_activity(&mut source);
    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
    assert!(source.emergency_retirement.is_some());
    assert!(source.control_rx.try_recv().is_err());
}

static PANIC_STORM_REPUBLISHES: AtomicUsize = AtomicUsize::new(0);

fn republish_panic_after_consume(emergency_sequence: &AtomicU64) {
    let count = PANIC_STORM_REPUBLISHES.fetch_add(1, Ordering::AcqRel) + 1;
    if count <= realtime_engine::synth::MAX_CONTROL_EVENTS_PER_CALLBACK + 1 {
        emergency_sequence.store(count as u64, Ordering::Release);
    }
}

#[test]
fn panic_storm_stays_within_callback_budget_and_carries_forward() {
    let (tx, mut source, retired_rx) = full_sample_source();
    for _ in 0..RETIREMENT_QUEUE_CAPACITY {
        source
            .retired_tx
            .try_send(RetiredAudioItem {
                state: None,
                event: None,
                #[cfg(test)]
                drop_probe: None,
            })
            .unwrap();
    }
    for _ in 0..RETIREMENT_BACKLOG_CAPACITY {
        source
            .retired_backlog
            .as_mut()
            .expect("retired backlog")
            .enqueue(RetiredAudioItem {
                state: None,
                event: None,
                #[cfg(test)]
                drop_probe: None,
            });
    }
    drop(retired_rx);
    seed_emergency_retirement(&mut source);
    PANIC_STORM_REPUBLISHES.store(0, Ordering::Release);
    source
        .control_rx
        .set_panic_consume_hook(republish_panic_after_consume);
    tx.send(EngineEvent::AllNotesOff).unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 10_000,
        at: None,
    })
    .unwrap();

    let first = source.drain_control_events();
    assert!(first.control_events <= realtime_engine::synth::MAX_CONTROL_EVENTS_PER_CALLBACK as u64);
    render_through_cut(&mut source);
    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
    assert!(source.emergency_retirement.is_some());
    assert_eq!(PANIC_STORM_REPUBLISHES.load(Ordering::Acquire), 1);

    let second = source.drain_control_events();
    assert!(second.control_events > 0);
    assert!(
        second.control_events <= realtime_engine::synth::MAX_CONTROL_EVENTS_PER_CALLBACK as u64
    );
    assert_eq!(PANIC_STORM_REPUBLISHES.load(Ordering::Acquire), 2);
    render_through_cut(&mut source);
    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
}

static LATE_PANICS: AtomicUsize = AtomicUsize::new(0);

fn publish_one_late_panic(emergency_sequence: &AtomicU64) {
    if LATE_PANICS.fetch_add(1, Ordering::AcqRel) == 0 {
        emergency_sequence.store(1, Ordering::Release);
    }
}

#[test]
fn a_panic_arriving_after_one_was_applied_waits_for_the_next_refill_and_silences_in_full() {
    let (tx, mut source, _retired_rx) = full_sample_source();
    LATE_PANICS.store(0, Ordering::Release);
    source
        .control_rx
        .set_panic_consume_hook(publish_one_late_panic);
    tx.send(EngineEvent::AllNotesOff).unwrap();

    source.drain_control_events();
    render_through_cut(&mut source);
    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
    source.engine.note_on(0, 36, 100, 10_000);
    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 1);

    source.drain_control_events();
    assert_eq!(LATE_PANICS.load(Ordering::Acquire), 2);
    render_through_cut(&mut source);
    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
}

pub(super) fn receive_retired_state(
    retired_rx: &crossbeam_channel::Receiver<RetiredAudioItem>,
) -> RetiredAudioState {
    let item = retired_rx.try_recv().expect("expected a retired state");
    assert!(item.event.is_none());
    item.state.expect("expected retired state payload")
}

#[test]
fn empty_retired_state_is_skipped() {
    let (_tx, rx) = event_queue();
    let mut source = EngineSource::new(rx, 44_100, AutoStartLoads::RASPBERRY_LATENCY);
    source.retire_state(RetiredAudioState::default());
    assert_eq!(source.retired_backlog_len(), 0);
}

mod burst_tests;
mod fx_state_tests;
