//! The headless session renders faster than real time, so CPU Guard must not read a block's
//! wall-clock time as load there, or a busy test machine would thin out dense passages.
use octessera_desktop_lib::headless::offline_engine_source;
use rodio_engine_source::{audio_load_status_channel, event_queue, EngineEvent};
use std::time::Duration;

/// Longer than the engine source's interval between load reports.
const LOAD_REPORT_WAIT: Duration = Duration::from_millis(150);

#[test]
fn the_headless_engine_source_gives_cpu_guard_no_load() {
    let (tx, rx) = event_queue();
    let mut source = offline_engine_source(rx);
    let (load_tx, load_rx) = audio_load_status_channel();
    source.set_load_status_tx(Some(load_tx));
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 60_000,
        at: None,
    })
    .expect("the note is queued");
    let block = source.block_frames() * 2;
    let rendered: Vec<f32> = source.by_ref().take(block * 64).collect();
    assert!(rendered.iter().any(|sample| *sample != 0.0));
    std::thread::sleep(LOAD_REPORT_WAIT);
    let _ = source.by_ref().take(block * 2).count();
    let reports: Vec<_> = std::iter::from_fn(|| load_rx.try_recv().ok()).collect();
    assert!(!reports.is_empty(), "a load report arrives");
    assert!(reports.iter().all(|status| status.ratio == 0.0));
}
