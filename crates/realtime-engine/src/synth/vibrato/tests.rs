use super::*;
use crate::synth::slot_bend::bend_ratio;
use crate::synth::tempo_clock::{TempoAnchor, TempoClock};

const RATE: u32 = 48_000;
const BLOCK: usize = 128;

fn config(depth_cents: f32, rate_hz: f32, delay_ms: f32, phase_deg: f32) -> VibratoConfig {
    VibratoConfig {
        enabled: true,
        depth_cents,
        rate_centi_hz: rate_hz * 100.0,
        delay_ms,
        phase_deg,
        ..VibratoConfig::default()
    }
}

/// The clock before its first anchor: 120 BPM from pulse 0.
fn beat() -> Beat {
    crate::synth::tempo_clock::TempoClock::new(RATE).beat_at(0)
}

/// The curve written out on its own: depth in cents, faded in linearly over the delay, on a sine
/// that starts at the phase, read at the start of each block.
fn expected_ratio(config: &VibratoConfig, frame: usize) -> f64 {
    let seconds = frame as f64 / f64::from(RATE);
    let delay = f64::from(config.delay_ms) / 1000.0;
    let fade = if delay == 0.0 {
        1.0
    } else {
        (seconds / delay).min(1.0)
    };
    let turns =
        f64::from(config.phase_deg) / 360.0 + f64::from(config.rate_centi_hz) / 100.0 * seconds;
    let cents = f64::from(config.depth_cents) * fade * (std::f64::consts::TAU * turns).sin();
    (cents / 1200.0).exp2()
}

fn ratios(config: &VibratoConfig, blocks: usize) -> Vec<f64> {
    let mut voice = VibratoVoice::start(config);
    (0..blocks)
        .map(|_| {
            bend_ratio(voice_pitch_st(
                0.0,
                config,
                &config.block_rate(&beat()),
                &mut voice,
                BLOCK,
                RATE,
            ))
        })
        .collect()
}

#[test]
fn the_pitch_factor_follows_the_written_curve_block_by_block() {
    for config in [
        config(20.0, 5.5, 0.0, 0.0),
        config(100.0, 12.0, 0.0, 90.0),
        config(35.0, 0.5, 500.0, 270.0),
        config(50.0, 7.25, 2000.0, 45.0),
    ] {
        for (block, ratio) in ratios(&config, 1_000).into_iter().enumerate() {
            let expected = expected_ratio(&config, block * BLOCK);
            assert!(
                (ratio - expected).abs() < 1e-5,
                "{config:?} block {block}: {ratio} vs {expected}"
            );
        }
    }
}

#[test]
fn depth_in_cents_sets_the_peak_ratio() {
    for depth in [1.0, 20.0, 50.0, 100.0] {
        let config = config(depth, 5.5, 0.0, 90.0);
        let mut voice = VibratoVoice::start(&config);
        let peak =
            bend_ratio(voice.next_block_st(&config, &config.block_rate(&beat()), BLOCK, RATE));
        let expected = (f64::from(depth) / 1200.0).exp2();
        assert!((peak - expected).abs() < 1e-6, "{depth}: {peak} {expected}");
    }
    let config = config(100.0, 5.5, 0.0, 270.0);
    let trough = bend_ratio(VibratoVoice::start(&config).next_block_st(
        &config,
        &config.block_rate(&beat()),
        BLOCK,
        RATE,
    ));
    assert!((trough - 2f64.powf(-1.0 / 12.0)).abs() < 1e-6, "{trough}");
}

#[test]
fn every_note_starts_at_the_phase() {
    for (phase, sign) in [
        (0.0, 0.0),
        (90.0, 1.0),
        (180.0, 0.0),
        (270.0, -1.0),
        (360.0, 0.0),
    ] {
        let config = config(40.0, 5.5, 0.0, phase);
        let first = VibratoVoice::start(&config).next_block_st(
            &config,
            &config.block_rate(&beat()),
            BLOCK,
            RATE,
        );
        assert!((first - 0.4 * sign).abs() < 1e-5, "{phase}: {first}");
    }
}

#[test]
fn a_delay_starts_the_note_straight_and_fades_the_vibrato_in() {
    let config = config(30.0, 5.0, 500.0, 90.0);
    let mut voice = VibratoVoice::start(&config);
    assert_eq!(
        voice.next_block_st(&config, &config.block_rate(&beat()), BLOCK, RATE),
        0.0
    );
    let delay_frames = RATE as usize / 2;
    let mut frame = BLOCK;
    let mut peaks = Vec::new();
    while frame < delay_frames * 2 {
        let offset = voice.next_block_st(&config, &config.block_rate(&beat()), BLOCK, RATE);
        let fade = (frame as f32 / delay_frames as f32).min(1.0);
        assert!(offset.abs() <= 0.3 * fade + 1e-6, "frame {frame}: {offset}");
        peaks.push((frame, offset.abs()));
        frame += BLOCK;
    }
    let late_peak = peaks
        .iter()
        .filter(|(frame, _)| *frame >= delay_frames)
        .map(|(_, offset)| *offset)
        .fold(0.0, f32::max);
    assert!((late_peak - 0.3).abs() < 0.002, "{late_peak}");
}

#[test]
fn off_or_depth_zero_leaves_the_bend_and_the_lfo_untouched() {
    let mut off = config(20.0, 5.5, 0.0, 90.0);
    off.enabled = false;
    let zero = config(0.0, 5.5, 0.0, 90.0);
    for config in [off, zero] {
        assert!(!config.is_active());
        let mut voice = VibratoVoice::start(&config);
        let before = voice;
        for bend in [0.0, -0.0, 2.5, -12.0] {
            let pitch = voice_pitch_st(
                bend,
                &config,
                &config.block_rate(&beat()),
                &mut voice,
                BLOCK,
                RATE,
            );
            assert_eq!(pitch.to_bits(), f32::to_bits(bend));
        }
        assert_eq!(voice, before);
    }
    assert!(!VibratoConfig::default().is_active());
}

#[test]
fn the_bend_and_the_vibrato_multiply() {
    let config = config(50.0, 5.5, 0.0, 90.0);
    let mut voice = VibratoVoice::start(&config);
    let pitch = voice_pitch_st(
        2.0,
        &config,
        &config.block_rate(&beat()),
        &mut voice,
        BLOCK,
        RATE,
    );
    let ratio = bend_ratio(pitch);
    let expected = bend_ratio(2.0) * (0.5_f64 / 12.0).exp2();
    assert!((ratio - expected).abs() < 1e-6, "{ratio} {expected}");
}

#[test]
fn set_clamps_each_param_and_reports_changes() {
    let mut config = VibratoConfig::default();
    assert_eq!(
        config.set(VibratoParamId::Enabled, 1.0),
        ScalarMutation::Changed
    );
    assert_eq!(
        config.set(VibratoParamId::Enabled, 1.0),
        ScalarMutation::Unchanged
    );
    assert!(config.enabled);
    assert_eq!(
        config.set(VibratoParamId::DepthCents, 500.0),
        ScalarMutation::Changed
    );
    assert_eq!(config.depth_cents, VIBRATO_DEPTH_CENTS_MAX);
    config.set(VibratoParamId::RateHz, 1.0);
    assert_eq!(config.rate_centi_hz, VIBRATO_RATE_CENTI_HZ.0);
    config.set(VibratoParamId::DelayMs, -5.0);
    assert_eq!(config.delay_ms, 0.0);
    config.set(VibratoParamId::PhaseDeg, 720.0);
    assert_eq!(config.phase_deg, VIBRATO_PHASE_DEG_MAX);
    assert_eq!(
        config.set(VibratoParamId::DepthCents, f32::NAN),
        ScalarMutation::Rejected
    );
    assert_eq!(
        config.set(VibratoParamId::Enabled, 0.0),
        ScalarMutation::Changed
    );
    assert!(!config.is_active());
}

#[test]
fn a_saved_vibrato_reads_its_keys_and_defaults_what_is_missing() {
    let config: VibratoConfig = serde_json::from_value(serde_json::json!({
        "enabled": true,
        "depthCents": 35,
        "rateHz": 725,
    }))
    .unwrap();
    assert_eq!(
        config,
        VibratoConfig {
            enabled: true,
            depth_cents: 35.0,
            rate_centi_hz: 725.0,
            ..VibratoConfig::default()
        }
    );
    assert_eq!(
        serde_json::to_value(VibratoConfig::default()).unwrap(),
        serde_json::json!({
            "enabled": false,
            "depthCents": 20.0,
            "rateHz": 550.0,
            "delayMs": 0.0,
            "phaseDeg": 0.0,
            "rateMode": 0,
            "ratePulses": 6.0,
            "phaseLock": true,
        })
    );
}

#[test]
fn a_delay_edit_reaches_new_notes_only() {
    let started = config(40.0, 5.0, 1000.0, 90.0);
    let mut held = VibratoVoice::start(&started);
    let edited = VibratoConfig {
        delay_ms: 0.0,
        ..started
    };
    let _ = held.next_block_st(&edited, &edited.block_rate(&beat()), BLOCK, RATE);
    let held_offset = held.next_block_st(&edited, &edited.block_rate(&beat()), BLOCK, RATE);
    let mut fresh = VibratoVoice::start(&edited);
    let fresh_offset = fresh.next_block_st(&edited, &edited.block_rate(&beat()), BLOCK, RATE);
    assert!(
        held_offset.abs() < 0.4 * 0.01,
        "the held note keeps fading in over its own 1 s Delay: {held_offset}"
    );
    assert!((fresh_offset - 0.4).abs() < 1e-5, "{fresh_offset}");
}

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
/// further than its rate plus the 2 Hz glide or 4 Hz (a slow note running ahead to its grid), or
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
        let step = grid_gap(voice.phase, last, 1.0);
        let most = (rate.hz.clamp(VIBRATO_RATE_HZ.0, VIBRATO_RATE_HZ.1) + 2.0).max(4.0)
            * BLOCK as f32
            / RATE as f32;
        let least = -0.01 / TAU;
        assert!(
            (least - 1e-6..=most + 1e-6).contains(&step),
            "block {block}: {step} turns, from {least} to {most}"
        );
    }
    let grid = block_rate(first + blocks)
        .on_beat
        .expect("a locked note")
        .grid;
    grid_gap(grid, voice.phase, 1.0).abs()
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
        "the clamped run had drifted off the grid and does not jump back"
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
