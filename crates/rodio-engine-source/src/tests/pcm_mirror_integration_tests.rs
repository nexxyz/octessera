use super::*;

#[test]
fn inline_source_publishes_the_exact_final_jack_block_once() {
    let (tx, rx) = event_queue();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 1_000,
        at: None,
    })
    .unwrap();
    let pair = new_pcm_mirror();
    let producer = pair.producer;
    let mut mirror = pair.consumer;
    let mut source =
        EngineSource::with_block_frames(rx, 44_100, 32, AutoStartLoads::RASPBERRY_LATENCY);
    source.set_pcm_mirror_producers([Some(producer), None]);

    let samples = PCM_MIRROR_TARGET_OCCUPANCY_FRAMES * 2;
    let jack: Vec<u32> = (0..samples)
        .map(|_| source.next().unwrap().to_bits())
        .collect();
    assert!(mirror.begin_callback(0));
    let mirrored: Vec<u32> = (0..samples)
        .map(|_| mirror.next_sample().unwrap().to_bits())
        .collect();

    assert_eq!(mirrored, jack);
    assert!(!mirror.begin_callback(0));
}

#[test]
fn dropping_source_invalidates_its_pcm_mirrors_before_shutdown_handoff() {
    let (_tx, rx) = event_queue();
    let pair = new_pcm_mirror();
    let mut mirror = pair.consumer;
    let mut source = EngineSource::new(
        rx,
        44_100,
        realtime_engine::synth::AutoStartLoads::RASPBERRY_LATENCY,
    );
    source.set_pcm_mirror_producers([Some(pair.producer), None]);

    drop(source);

    assert!(!mirror.begin_callback(0));
}
