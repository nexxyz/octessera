use super::timed_event_tests::inline_source;
use super::*;

/// A source sounding a note, its blocks rendered until the note sounds.
fn sounding_source(offline: bool) -> (EngineEventSender, EngineSource) {
    let (tx, mut source) = inline_source();
    if offline {
        source.set_renders_offline();
    }
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 60_000,
        at: None,
    })
    .expect("the note is queued");
    for _ in 0..64 {
        source.refill();
    }
    assert!(source.buf.iter().any(|sample| *sample != 0.0));
    (tx, source)
}

#[test]
fn a_live_render_gives_cpu_guard_the_load_of_the_block_it_just_timed() {
    let (_tx, mut source) = sounding_source(false);
    source.telemetry = EngineTelemetry::default();
    let before = source.engine.audio_load_status().ratio;
    source.refill();
    let mut timed = source.engine.audio_load_status();
    source.telemetry.apply_to_status(&mut timed);
    let block = timed.block_ratio_max;
    assert!(block > 0.0);
    assert_eq!(timed.ratio, 0.9 * before + 0.1 * block.clamp(0.0, 2.0));
}

#[test]
fn an_offline_render_gives_cpu_guard_no_load_from_its_wall_clock_time() {
    let (_tx, source) = sounding_source(true);
    assert_eq!(source.engine.audio_load_status().ratio, 0.0);
}
