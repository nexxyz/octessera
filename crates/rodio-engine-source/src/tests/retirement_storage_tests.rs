use super::retirement_tests::empty_retired_item;
use super::*;
use realtime_engine::synth::{
    default_synth_config, prepare_instrument_slot_config, InstrumentSlotConfig, SampleBuffer,
    DEFAULT_PAN_POSITIONS,
};

fn prepared_slot() -> realtime_engine::synth::PreparedInstrumentSlot {
    prepare_instrument_slot_config(InstrumentSlotConfig {
        fm: None,
        pluck: None,
        drum: None,
        kind: "synth".into(),
        synth: default_synth_config(),
        mixer: None,
        vibrato: Default::default(),
        voicing: Default::default(),
    })
}

#[test]
fn retirement_saturation_blocks_owner_work_but_not_musical_work() {
    let (tx, rx) = event_queue();
    let (mut source, _retired_rx) = EngineSource::with_test_retirement_receiver(rx, 44_100);
    source.fill_retirement_storage(RETIREMENT_BACKLOG_CAPACITY);
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 1,
        config: realtime_engine::synth::prepare_audio_config(
            realtime_engine::synth::InstrumentsConfig {
                instruments: Vec::new(),
                mixer: None,
                pan_positions: DEFAULT_PAN_POSITIONS,
                master_volume: 100.0,
            },
            None,
            None,
            44_100,
        ),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 100,
        at: None,
    })
    .unwrap();
    assert_eq!(source.drain_control_events().control_events, 1);
    assert!(source.engine.profile_snapshot().active_synth_voices > 0);
    assert!(source.control_rx.try_recv().is_ok());
}

#[test]
fn retirement_disconnect_fails_closed_for_structural_work() {
    let (tx, rx) = event_queue();
    let (mut source, retired_rx) = EngineSource::with_test_retirement_receiver(rx, 44_100);
    source.retirement.backlog.enqueue(empty_retired_item());
    drop(retired_rx);
    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 1,
        config: prepared_slot(),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 100,
        at: None,
    })
    .unwrap();
    assert_eq!(source.drain_control_events().control_events, 1);
    assert!(source.control_rx.try_recv().is_ok());
}

#[test]
fn pending_render_retirement_is_deferred_when_storage_is_full() {
    let (_tx, rx) = event_queue();
    let (mut source, _actual_retired_rx) = EngineSource::with_test_retirement_receiver(rx, 44_100);
    let _ = source.engine.preview_sample(SampleBuffer {
        samples: vec![0.25].into(),
        channels: 1,
        sample_rate: 44_100,
    });
    source.fill_retirement_storage(RETIREMENT_BACKLOG_CAPACITY);
    let _ = source.next();
    assert_eq!(source.retired_backlog_len(), RETIREMENT_BACKLOG_CAPACITY);
}

#[test]
fn retirement_ring_prefault_writes_every_slot_and_leaves_the_ring_empty() {
    let (retired_tx, retired_rx) = crossbeam_channel::bounded(RETIREMENT_QUEUE_CAPACITY);
    assert_eq!(
        retired_audio_backlog::prefault_retirement_ring(&retired_tx, &retired_rx),
        RETIREMENT_QUEUE_CAPACITY
    );
    assert!(retired_rx.is_empty());
}

#[test]
fn new_retirement_backlog_is_empty_after_prefault() {
    let backlog = retired_audio_backlog::RetiredAudioBacklog::new();
    assert_eq!(backlog.items.len(), RETIREMENT_BACKLOG_CAPACITY);
    assert!(backlog.items.iter().all(Option::is_none));
    assert_eq!((backlog.read, backlog.write, backlog.len), (0, 0, 0));
}
