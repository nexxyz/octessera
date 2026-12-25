use super::*;
use std::f32::consts::TAU;

const RATE: u32 = 48_000;

fn params() -> VocoderParams {
    VocoderParams {
        mix: 1.0,
        shift_semis: 0.0,
        noise: 0.0,
        attack_ms: 5.0,
        release_ms: 40.0,
    }
}

fn sine(hz: f32, frame: usize) -> f32 {
    0.2 * (TAU * hz * frame as f32 / RATE as f32).sin()
}

fn noise(frame: usize) -> f32 {
    ((frame * 7_919 % 1_013) as f32 / 506.5 - 1.0) * 0.5
}

/// The settled level with `source` as the source and `carrier` as the bus.
fn level(
    params: &VocoderParams,
    carrier: impl Fn(usize) -> f32,
    source: impl Fn(usize) -> f32,
) -> f32 {
    let mut state = VocoderState::new(RATE);
    let frames = RATE as usize / 2;
    let sum = (0..frames)
        .map(|frame| process_vocoder(&mut state, carrier(frame), params, source(frame), RATE))
        .skip(frames / 2)
        .map(|y| y * y)
        .sum::<f32>();
    (sum / (frames / 2) as f32).sqrt()
}

#[test]
fn a_band_of_the_bus_plays_only_while_the_source_is_loud_in_the_same_band() {
    let hz = |band: i32| LOWEST_HZ * 100.0_f32.powf(band as f32 / 15.0);
    let same = level(&params(), |f| sine(hz(6), f), |f| sine(hz(6), f));
    let octave_off = level(&params(), |f| sine(hz(6), f), |f| sine(hz(10), f));
    let silent = level(&params(), |f| sine(hz(6), f), |_| 0.0);
    assert!(same > 0.05, "{same}");
    assert!(octave_off < same * 0.03, "{same} and {octave_off}");
    assert!(silent < 1.0e-6, "{silent}");
}

/// Shift plays what the source says in one place somewhere else on the bus.
#[test]
fn shift_moves_the_source_bands_up_and_down_the_bus() {
    for semis in [-12.0, 12.0] {
        let shifted = VocoderParams {
            shift_semis: semis,
            ..params()
        };
        let moved = 800.0 * 2.0_f32.powf(semis / 12.0);
        let there = level(&shifted, |f| sine(moved, f), |f| sine(800.0, f));
        let here = level(&shifted, |f| sine(800.0, f), |f| sine(800.0, f));
        assert!(there > here * 5.0, "{semis}: {there} and {here}");
    }
}

/// Noise lets a dark bus speak the source's consonants, and never sounds without the bus.
#[test]
fn noise_adds_highs_to_a_dark_bus_and_none_to_a_silent_one() {
    let hiss = |f| noise(f);
    let noisy = VocoderParams {
        noise: 1.0,
        ..params()
    };
    let dark = level(&params(), |f| sine(110.0, f), hiss);
    let bright = level(&noisy, |f| sine(110.0, f), hiss);
    assert!(bright > dark * 1.2, "{dark} to {bright}");
    assert!(level(&noisy, |_| 0.0, hiss) < 1.0e-6);
}

/// The filters add up to an even response: a source that is equally loud in every band leaves
/// tones across the range within 3 dB of the rise the makeup gives them.
#[test]
fn neighboring_bands_add_up_without_holes() {
    let flat = |hz: f32| {
        let mut state = VocoderState::new(RATE);
        let sum = (0..RATE as usize / 2)
            .map(|frame| {
                state.env = [1.0; BANDS + 2 * SHIFT_ROOM];
                let y = state.speak(sine(hz, frame), 0.0, &params());
                if frame < RATE as usize / 4 {
                    0.0
                } else {
                    y * y
                }
            })
            .sum::<f32>();
        (sum / (RATE as f32 / 4.0)).sqrt() / (hz / 1_000.0).sqrt()
    };
    let levels: Vec<f32> = (0..60)
        .map(|step| flat(100.0 * 80.0_f32.powf(step as f32 / 59.0)))
        .collect();
    let lowest = levels.iter().copied().fold(f32::MAX, f32::min);
    let highest = levels.iter().copied().fold(0.0, f32::max);
    assert!(highest / lowest < 1.42, "{lowest} to {highest}");
}

#[test]
fn it_stays_finite_and_bounded_at_every_extreme() {
    for shift_semis in [-12.0, 12.0] {
        for ms in [1.0, 5_000.0] {
            for amount in [0.0, 1.0] {
                let settings = VocoderParams {
                    mix: 1.0,
                    shift_semis,
                    noise: amount,
                    attack_ms: ms,
                    release_ms: ms,
                };
                let mut state = VocoderState::new(RATE);
                for frame in 0..RATE as usize {
                    let source = match frame / 700 % 5 {
                        0 => 0.0,
                        1 => 40.0 * noise(frame),
                        2 => f32::NAN,
                        3 => f32::NEG_INFINITY,
                        _ => noise(frame),
                    };
                    let y = process_vocoder(&mut state, noise(frame), &settings, source, RATE);
                    assert!(y.abs() <= 1.5);
                }
            }
        }
    }
}

#[test]
fn mix_zero_leaves_the_bus_alone() {
    let dry = VocoderParams {
        mix: 0.0,
        ..params()
    };
    let mut state = VocoderState::new(RATE);
    for frame in 0..4_800 {
        let x = noise(frame);
        assert_eq!(process_vocoder(&mut state, x, &dry, x, RATE), x);
    }
}

/// Long after the sound no filter and no envelope holds a denormal, on which the processor
/// would slow down.
#[test]
fn silence_after_sound_leaves_no_denormals() {
    let mut state = VocoderState::new(RATE);
    for frame in 0..RATE as usize * 4 {
        let x = if frame < 4_800 { noise(frame) } else { 0.0 };
        process_vocoder(&mut state, x, &params(), x, RATE);
        if frame % 64 == 0 {
            let stages = state.source.iter().chain(&state.carrier);
            let denormals = stages
                .flat_map(|stage| stage.s1.iter().chain(&stage.s2))
                .chain(&state.env)
                .filter(|value| value.is_subnormal())
                .count();
            assert_eq!(denormals, 0, "frame {frame}");
        }
    }
}
