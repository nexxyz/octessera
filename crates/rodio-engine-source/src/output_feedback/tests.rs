use super::super::*;
use realtime_engine::synth::{prepare_audio_config, InstrumentsConfig, DEFAULT_PAN_POSITIONS};

const RATE: u32 = 48_000;

fn misses(source: &EngineSource) -> u32 {
    source.engine.audio_load_status().audio_misses
}

/// A source whose output began a call, then took a patch load's config in that call.
fn source_that_took_a_patch_load_mid_call() -> (EngineEventSender, EngineSource) {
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
        config: prepare_audio_config(config, None, None, RATE).for_patch_load(1),
    })
    .expect("the config is queued");
    source.refill();
    assert_eq!(misses(&source), 0);
    (tx, source)
}

#[test]
fn a_late_write_of_a_call_that_began_before_a_patch_load_counts_for_the_old_sound() {
    let (_tx, mut source) = source_that_took_a_patch_load_mid_call();
    source.begin_output_callback(true);
    assert_eq!(misses(&source), 0);
}

#[test]
fn a_late_write_of_a_call_after_the_patch_load_counts_for_it() {
    let (_tx, mut source) = source_that_took_a_patch_load_mid_call();
    source.begin_output_callback(false);
    source.begin_output_callback(true);
    assert_eq!(misses(&source), 1);
}
