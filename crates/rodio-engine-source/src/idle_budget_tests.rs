use super::*;

const RATE: u32 = 48_000;
const BLOCK: usize = 128;

#[test]
fn cpu_guard_recovers_while_the_inline_output_skips_idle_blocks() {
    let (_tx, rx) = event_queue();
    let mut source =
        EngineSource::with_block_frames(rx, RATE, BLOCK, AutoStartLoads::RASPBERRY_LATENCY);
    source.begin_output_callback(true);
    assert_eq!(source.engine.audio_load_status().voice_budget, 8);
    for _ in 0..(20 * RATE as usize / BLOCK) {
        source.refill();
    }
    assert!(source.engine.is_idle());
    assert_eq!(source.engine.audio_load_status().voice_budget, 256);
}
