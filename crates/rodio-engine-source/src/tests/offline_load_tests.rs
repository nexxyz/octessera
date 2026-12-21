use super::timed_event_tests::inline_source;
use super::*;

/// The load CPU Guard follows after a sounding note's blocks are rendered.
fn load_after_rendering(offline: bool) -> f32 {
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
    source.engine.audio_load_status().ratio
}

#[test]
fn an_offline_render_gives_cpu_guard_no_load_from_its_wall_clock_time() {
    assert!(load_after_rendering(false) > 0.0);
    assert_eq!(load_after_rendering(true), 0.0);
}
