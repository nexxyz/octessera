use super::*;
use std::f32::consts::TAU;

const RATE: u32 = 48_000;

fn params(amount: f32) -> FilterFollowParams {
    FilterFollowParams {
        center_hz: 800.0,
        amount,
        q: 1.0,
        attack_ms: 5.0,
        release_ms: 100.0,
    }
}

/// The level of a steady tone of `hz` through the filter once it has settled on `source`.
fn level(params: &FilterFollowParams, hz: f32, source: f32) -> f32 {
    let mut state = FilterFollowState::new();
    let frames = RATE as usize;
    let sum = (0..frames)
        .map(|frame| {
            let x = 0.5 * (TAU * hz * frame as f32 / RATE as f32).sin();
            process_filter_follow(&mut state, x, params, source, RATE)
        })
        .skip(frames / 2)
        .map(|y| y * y)
        .sum::<f32>();
    (sum / (frames / 2) as f32).sqrt()
}

#[test]
fn a_loud_source_opens_the_filter_at_a_positive_amount_and_closes_it_at_a_negative_one() {
    for (amount, louder) in [(0.8, true), (-0.8, false)] {
        let quiet = level(&params(amount), 1_500.0, 0.0);
        let loud = level(&params(amount), 1_500.0, 0.6);
        assert_eq!(loud > quiet, louder, "{amount}: {quiet} to {loud}");
        assert!(
            (loud / quiet).log2().abs() > 1.0,
            "{amount}: {quiet} to {loud}"
        );
    }
    let still = params(0.0);
    assert_eq!(
        level(&still, 1_500.0, 0.0).to_bits(),
        level(&still, 1_500.0, 0.6).to_bits()
    );
}

#[test]
fn the_cutoff_reaches_two_octaves_at_a_quarter_scale_source_and_full_amount() {
    let settings = params(1.0);
    let mut state = FilterFollowState::new();
    for _ in 0..RATE {
        process_filter_follow(&mut state, 0.0, &settings, 0.25, RATE);
    }
    let (cutoff, _) = state.filt.prepared_cutoff_and_q();
    assert!((cutoff - 3_200.0).abs() < 5.0, "{cutoff}");
}

/// The filter stays finite and bounded at both ends of every row, on a source that jumps between
/// silence and more than full scale and on a broken one, and works again on a clean one.
#[test]
fn it_stays_stable_at_every_extreme() {
    for center_hz in [40.0, 12_000.0] {
        for amount in [-1.0, 1.0] {
            for q in [0.25, 20.0] {
                for ms in [1.0, 5_000.0] {
                    let settings = FilterFollowParams {
                        center_hz,
                        amount,
                        q,
                        attack_ms: ms,
                        release_ms: ms,
                    };
                    let mut state = FilterFollowState::new();
                    for frame in 0..RATE as usize {
                        let source = match frame / 700 % 4 {
                            0 => 0.0,
                            1 => 3.0,
                            2 => f32::NAN,
                            _ => f32::INFINITY,
                        };
                        let x = ((frame * 7_919 % 1_013) as f32 / 506.5 - 1.0) * 0.5;
                        let y = process_filter_follow(&mut state, x, &settings, source, RATE);
                        assert!(y.abs() <= 1.5);
                    }
                    assert!(state.filt.is_finite() && state.env.is_finite());
                }
            }
        }
    }
}

/// The coarser coefficient steps are not heard as clicks: even at the fastest Attack the output
/// bends no more sharply than with new coefficients every frame.
#[test]
fn a_fast_sweep_is_as_smooth_as_one_updated_every_frame() {
    let settings = FilterFollowParams {
        attack_ms: 1.0,
        release_ms: 20.0,
        ..params(1.0)
    };
    let sharpest_bend = |every_frame: bool| {
        let mut state = FilterFollowState::new();
        let (mut last, mut slope, mut sharpest) = (0.0_f32, 0.0_f32, 0.0_f32);
        for frame in 0..RATE as usize {
            let x = 0.5 * (TAU * 300.0 * frame as f32 / RATE as f32).sin();
            let source = if frame / 6_000 % 2 == 1 { 0.7 } else { 0.0 };
            if every_frame {
                state.control_frame = 0;
            }
            let y = process_filter_follow(&mut state, x, &settings, source, RATE);
            sharpest = sharpest.max((y - last - slope).abs());
            (last, slope) = (y, y - last);
        }
        sharpest
    };
    let (stepped, smooth) = (sharpest_bend(false), sharpest_bend(true));
    assert!(stepped < 1.5 * smooth, "{stepped} against {smooth}");
}

#[test]
fn silence_after_sound_leaves_no_denormals() {
    for release_ms in [1.0, 5_000.0] {
        let settings = FilterFollowParams {
            release_ms,
            ..params(-1.0)
        };
        let mut state = FilterFollowState::new();
        for frame in 0..RATE * 40 {
            let sound = if frame < 4_800 { 0.5 } else { 0.0 };
            process_filter_follow(&mut state, sound, &settings, sound, RATE);
            let filt = &state.filt;
            assert!([filt.x1, filt.x2, filt.y1, filt.y2, state.env]
                .iter()
                .all(|value| !value.is_subnormal()));
        }
    }
}
