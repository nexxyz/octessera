use super::super::*;
use realtime_engine::synth::{prepare_audio_config, InstrumentsConfig, DEFAULT_PAN_POSITIONS};

const RATE: u32 = 48_000;

fn misses(source: &EngineSource) -> (u32, u64) {
    let status = source.engine.audio_load_status();
    (status.audio_misses, status.audio_miss_epoch)
}

/// A source whose output began a call in epoch 0, then took a config of epoch 1 in that call.
fn source_that_took_a_new_epoch_mid_call() -> (EngineEventSender, EngineSource) {
    let (tx, rx) = event_queue();
    let mut source =
        EngineSource::with_block_frames(rx, RATE, 128, AutoStartLoads::RASPBERRY_LATENCY);
    source.begin_output_callback(false);
    let config = InstrumentsConfig {
        instruments: Vec::new(),
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    };
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 1,
        config: prepare_audio_config(config, None, None, RATE).for_miss_epoch(1),
    })
    .expect("the config is queued");
    source.refill();
    assert_eq!(misses(&source), (0, 1));
    (tx, source)
}

#[test]
fn a_late_write_of_a_call_that_began_before_a_new_epoch_counts_for_the_old_sound() {
    let (_tx, mut source) = source_that_took_a_new_epoch_mid_call();
    source.begin_output_callback(true);
    assert_eq!(misses(&source), (0, 1));
}

#[test]
fn a_late_write_of_a_call_in_the_new_epoch_counts_for_it() {
    let (_tx, mut source) = source_that_took_a_new_epoch_mid_call();
    source.begin_output_callback(false);
    source.begin_output_callback(true);
    assert_eq!(misses(&source), (1, 1));
}
