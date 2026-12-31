use super::*;

const BLOCK_SECONDS: f32 = 256.0 / 48_000.0;
const RANGE: (f32, f32) = (0.02, 20.0);

/// Glides an LFO at `hz` that a lock change left `gap` radians off its beat (positive: the beat
/// ahead) onto it, block by block, and returns how long it took and the slowest and fastest
/// rate it played on the way.
fn glide(hz: f32, gap: f32) -> (f32, f32, f32) {
    let mut lock = BeatLock::landed(None);
    let (mut beat, mut phase) = (gap.rem_euclid(TAU), 0.0_f32);
    let (mut slowest, mut fastest) = (f32::MAX, 0.0_f32);
    for block in 0..2_000 {
        let (rate, lands) = lock.rate_hz((96.0, 0.0), hz, RANGE, Some(phase_gap(beat, phase, TAU)));
        if lands {
            return (block as f32 * BLOCK_SECONDS, slowest, fastest);
        }
        slowest = slowest.min(rate);
        fastest = fastest.max(rate);
        phase = (phase + TAU * rate * BLOCK_SECONDS).rem_euclid(TAU);
        beat = (beat + TAU * hz * BLOCK_SECONDS).rem_euclid(TAU);
    }
    panic!("{hz} Hz never landed from {gap} rad");
}

/// A small backward Phase edit on a slow locked LFO (8/1 at 60 BPM, 1/32 Hz, and the slowest
/// 0.02 Hz) slows it down to land within about a second and a half: it never stops, never runs
/// faster than its own rate, so it never sweeps the cycle round to the beat.
#[test]
fn a_slow_lfo_a_little_ahead_of_its_beat_slows_down_to_it() {
    for (hz, degrees) in [(1.0 / 32.0, 5.0), (1.0 / 32.0, 10.0), (0.02, 5.0)] {
        let (seconds, slowest, fastest) = glide(hz, -f32::to_radians(degrees));
        assert!(seconds <= 1.5, "{hz} Hz, {degrees}°: {seconds} s");
        assert!(
            slowest >= SLOWEST_SHARE * hz,
            "{hz} Hz, {degrees}°: {slowest} Hz"
        );
        assert!(fastest <= hz, "{hz} Hz, {degrees}°: {fastest} Hz");
    }
}

/// From 0.02 to 20 Hz, a beat anywhere up to half a turn behind or ahead lands within about a
/// second and a half, the LFO never stops, and it is never more than 4 Hz faster than its rate.
#[test]
fn every_catch_up_lands_within_a_second_and_a_half_without_stopping() {
    for step in 0..=60 {
        let hz = 0.02 * 1_000.0_f32.powf(step as f32 / 60.0);
        for eighth in 1..=40 {
            let gap = (eighth as f32 / 40.0 - 0.001) * std::f32::consts::PI;
            for gap in [gap, -gap] {
                let (seconds, slowest, fastest) = glide(hz, gap);
                assert!(seconds <= 1.65, "{hz} Hz, {gap} rad: {seconds} s");
                assert!(
                    slowest >= SLOWEST_SHARE * hz,
                    "{hz} Hz, {gap} rad: {slowest} Hz"
                );
                assert!(fastest <= hz + 4.0, "{hz} Hz, {gap} rad: {fastest} Hz");
            }
        }
    }
}

/// A beat ahead of the LFO still pulls it ahead by at most 2 Hz over its rate, and a slow LFO far
/// ahead of its beat, where slowing would take longer, still runs on round to it.
#[test]
fn a_beat_ahead_glides_up_and_a_slow_lfo_far_ahead_runs_round() {
    for hz in [0.02, 1.0 / 32.0, 0.5, 2.0, 8.0] {
        let (_, slowest, fastest) = glide(hz, 0.5 * std::f32::consts::PI);
        assert!(
            slowest >= hz && fastest <= hz + 2.0,
            "{hz} Hz: {slowest}..{fastest} Hz"
        );
    }
    let (_, _, fastest) = glide(1.0 / 32.0, -f32::to_radians(90.0));
    assert!(fastest > 1.0, "{fastest} Hz");
}

/// Whichever way a slow LFO takes, it keeps it until it lands: a slowing LFO never turns round
/// to run ahead, and one running ahead never falls back to waiting.
#[test]
fn a_slow_lfo_keeps_the_way_it_chose() {
    let hz = 1.0 / 32.0;
    for degrees in 1..180 {
        let ahead = f32::to_radians(degrees as f32);
        let slowing = lands_sooner_slowing(ahead, hz);
        let (_, slowest, fastest) = glide(hz, -ahead);
        if slowing {
            assert!(fastest <= hz, "{degrees}°: {fastest} Hz");
        } else {
            assert!(slowest > hz, "{degrees}°: {slowest} Hz");
        }
    }
}
