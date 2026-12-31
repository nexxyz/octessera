//! Vibrato's Note rate and Phase Lock: a rate in pulses follows the tempo, and a locked LFO sits
//! on the beat and glides back onto it after a change.

use super::tests::{config, BLOCK, RATE};
use super::*;
use crate::synth::tempo_clock::{TempoAnchor, TempoClock};

fn note(pulses: f32, lock: bool, phase_deg: f32) -> VibratoConfig {
    VibratoConfig {
        rate_mode: 1,
        rate_pulses: pulses,
        phase_lock: lock,
        ..config(40.0, 5.5, 0.0, phase_deg)
    }
}

/// The clock after a Start at `bpm` on frame 0.
fn started_at(bpm: f32) -> TempoClock {
    let mut clock = TempoClock::new(RATE);
    clock.anchor(TempoAnchor::Snap { bpm, pulse: 0.0 }, 0);
    clock
}

fn offsets(config: &VibratoConfig, clock: &TempoClock, from: usize, blocks: usize) -> Vec<f32> {
    let mut voice = VibratoVoice::start(config);
    (from..from + blocks)
        .map(|block| {
            let beat = clock.beat_at((block * BLOCK) as u64);
            voice.next_block_st(config, &config.block_rate(&beat), BLOCK, RATE)
        })
        .collect()
}

#[test]
fn an_unlocked_note_at_120_plays_its_hz_twin_bit_for_bit() {
    let clock = TempoClock::new(RATE);
    for (pulses, hz) in [(24.0, 2.0), (6.0, 8.0), (12.0, 4.0), (96.0, 0.5)] {
        let hz_twin = config(40.0, hz, 0.0, 90.0);
        let note = note(pulses, false, 90.0);
        let (twin, synced) = (
            offsets(&hz_twin, &clock, 0, 500),
            offsets(&note, &clock, 0, 500),
        );
        assert!(
            twin.iter()
                .zip(&synced)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "{pulses} pulses vs {hz} Hz"
        );
    }
}

#[test]
fn locked_notes_started_apart_share_the_beat_phase() {
    let clock = TempoClock::new(RATE);
    let config = note(6.0, true, 0.0);
    let early = offsets(&config, &clock, 0, 300);
    let late = offsets(&config, &clock, 47, 253);
    for (block, offset) in late.iter().enumerate() {
        assert_eq!(
            offset.to_bits(),
            early[block + 47].to_bits(),
            "block {block}"
        );
    }
    let unlocked = note(6.0, false, 0.0);
    let late_free = offsets(&unlocked, &clock, 47, 1);
    assert_eq!(late_free[0], 0.0, "a free note restarts at Phase");
}

#[test]
fn a_locked_phase_is_an_offset_from_the_beat() {
    let clock = TempoClock::new(RATE);
    let beat_frames = 24_000;
    for (phase, expected) in [(0.0, 0.0), (90.0, 0.4), (180.0, 0.0), (270.0, -0.4)] {
        let config = note(24.0, true, phase);
        let mut voice = VibratoVoice::start(&config);
        for beat in 1..5 {
            let at = clock.beat_at(beat * beat_frames);
            let offset = voice.next_block_st(&config, &config.block_rate(&at), BLOCK, RATE);
            assert!(
                (offset - expected).abs() < 1e-5,
                "{phase} beat {beat}: {offset}"
            );
        }
    }
}

#[test]
fn a_locked_note_sits_on_the_beat_after_start_and_after_a_tempo_change() {
    let start = 10_000;
    let mut clock = TempoClock::new(RATE);
    clock.anchor(
        TempoAnchor::Snap {
            bpm: 100.0,
            pulse: 0.0,
        },
        start,
    );
    let config = note(24.0, true, 90.0);
    let mut voice = VibratoVoice::start(&config);
    let at = clock.beat_at(start);
    assert!(
        (voice.next_block_st(&config, &config.block_rate(&at), BLOCK, RATE) - 0.4).abs() < 1e-5
    );
    let retime = start + 3 * 28_800;
    clock.anchor(TempoAnchor::Tempo { bpm: 80.0 }, retime);
    for beat in 0..4 {
        let at = clock.beat_at(retime + beat * 36_000);
        let offset = voice.next_block_st(&config, &config.block_rate(&at), BLOCK, RATE);
        assert!(
            (offset - 0.4).abs() < 1e-4,
            "beat {beat} at 80 BPM: {offset}"
        );
    }
}

/// Plays `blocks` blocks of a held note from block `first`, asserting no block moves its LFO
/// further than its rate plus the 2 Hz glide or 4 Hz (a slow note running ahead to its beat), or
/// back by more than the 0.01 radians it lands from, and returns how far it then sits off the beat.
fn glide(
    voice: &mut VibratoVoice,
    config: &VibratoConfig,
    clock: &TempoClock,
    first: usize,
    blocks: usize,
) -> f32 {
    let block_rate = |block: usize| config.block_rate(&clock.beat_at((block * BLOCK) as u64));
    for block in first..first + blocks {
        let rate = block_rate(block);
        let last = voice.phase;
        voice.next_block_st(config, &rate, BLOCK, RATE);
        let step = phase_gap(voice.phase, last, 1.0);
        let most = (rate.hz.clamp(VIBRATO_RATE_HZ.0, VIBRATO_RATE_HZ.1) + 2.0).max(4.0)
            * BLOCK as f32
            / RATE as f32;
        let least = -0.01 / TAU;
        assert!(
            (least - 1e-6..=most + 1e-6).contains(&step),
            "block {block}: {step} turns, from {least} to {most}"
        );
    }
    let on_beat = block_rate(first + blocks)
        .on_beat
        .expect("a locked note")
        .phase;
    phase_gap(on_beat, voice.phase, 1.0).abs()
}

#[test]
fn a_clamped_locked_note_runs_free_and_glides_back_once_in_range() {
    let retime = 400 * BLOCK as u64;
    let mut clock = started_at(40.0);
    clock.anchor(TempoAnchor::Tempo { bpm: 120.0 }, retime);
    let config = note(96.0, true, 0.0);
    let mut voice = VibratoVoice::start(&config);
    let step = 0.5 * BLOCK as f32 / RATE as f32;
    let mut expected = 0.0_f32;
    for block in 0..400 {
        let at = clock.beat_at((block * BLOCK) as u64);
        voice.next_block_st(&config, &config.block_rate(&at), BLOCK, RATE);
        expected = (expected + step).fract();
        assert_eq!(voice.phase.to_bits(), expected.to_bits(), "block {block}");
    }
    assert!(
        glide(&mut voice, &config, &clock, 400, 1) > 0.01,
        "the clamped run had drifted off the beat and does not jump back"
    );
    assert!(glide(&mut voice, &config, &clock, 401, 800) < 1e-5);
}

#[test]
fn a_held_locked_note_glides_onto_the_beat_after_a_note_or_lock_change() {
    let clock = started_at(120.0);
    let mut config = note(24.0, true, 90.0);
    let mut voice = VibratoVoice::start(&config);
    assert!(glide(&mut voice, &config, &clock, 0, 100) < 1e-5);
    config.rate_pulses = 36.0;
    assert!(glide(&mut voice, &config, &clock, 100, 1) > 0.01);
    assert!(glide(&mut voice, &config, &clock, 101, 800) < 1e-5);
    config.phase_lock = false;
    for block in 901..1_000 {
        let rate = config.block_rate(&clock.beat_at((block * BLOCK) as u64));
        voice.next_block_st(&config, &rate, BLOCK, RATE);
    }
    config.phase_lock = true;
    config.phase_deg = 0.0;
    assert!(glide(&mut voice, &config, &clock, 1_000, 1) > 0.01);
    assert!(glide(&mut voice, &config, &clock, 1_001, 800) < 1e-5);
}

#[test]
fn a_phase_edit_on_a_held_locked_note_glides_onto_the_new_offset() {
    let clock = started_at(120.0);
    let mut config = note(24.0, true, 0.0);
    let mut voice = VibratoVoice::start(&config);
    assert!(glide(&mut voice, &config, &clock, 0, 100) < 1e-5);
    config.phase_deg = 90.0;
    assert!(glide(&mut voice, &config, &clock, 100, 1) > 0.2);
    assert!(glide(&mut voice, &config, &clock, 101, 800) < 1e-5);
}

#[test]
fn a_note_rate_plays_inside_the_hz_range_at_both_ends() {
    let fast = started_at(240.0).beat_at(0);
    let slow = started_at(40.0).beat_at(0);
    for lock in [false, true] {
        for (pulses, beat, hz) in [(2.0, &fast, 12.0), (96.0, &slow, 0.5)] {
            let config = note(pulses, lock, 0.0);
            let mut voice = VibratoVoice::start(&config);
            voice.next_block_st(&config, &config.block_rate(beat), BLOCK, RATE);
            let turns = voice.phase - VibratoVoice::start(&config).phase;
            let expected = hz * BLOCK as f32 / RATE as f32;
            assert!(
                (turns - expected).abs() < 1e-6,
                "{pulses} lock {lock}: {turns}"
            );
        }
    }
}

#[test]
fn set_takes_the_note_rows() {
    let mut config = VibratoConfig::default();
    assert_eq!(
        config.set(VibratoParamId::RateMode, 1.0),
        ScalarMutation::Changed
    );
    assert_eq!(config.rate_mode, 1);
    config.set(VibratoParamId::RatePulses, 500.0);
    assert_eq!(config.rate_pulses, VIBRATO_RATE_PULSES.1);
    assert_eq!(
        config.set(VibratoParamId::PhaseLock, 1.0),
        ScalarMutation::Unchanged
    );
    assert_eq!(
        config.set(VibratoParamId::PhaseLock, 0.0),
        ScalarMutation::Changed
    );
    assert!(!config.phase_lock);
}
