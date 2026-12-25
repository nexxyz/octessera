use super::*;
use std::f32::consts::TAU;

const RATE: u32 = 48_000;

fn params(threshold: f32, amount: f32, attack_ms: f32, release_ms: f32) -> GateParams {
    GateParams {
        threshold,
        amount,
        attack_ms,
        release_ms,
    }
}

/// The gate's gain on a steady 1.0 while it hears `source` for `seconds`.
fn gains(
    gate: &mut GateState,
    params: &GateParams,
    seconds: f32,
    source: impl Fn(f32) -> f32,
) -> Vec<f32> {
    (0..(seconds * RATE as f32) as usize)
        .map(|frame| process_gate(gate, 1.0, params, source(frame as f32 / RATE as f32), RATE))
        .collect()
}

#[test]
fn the_bus_is_heard_only_while_the_source_is_loud() {
    let mut gate = GateState::default();
    let settings = params(0.3, 1.0, 5.0, 50.0);
    let quiet = gains(&mut gate, &settings, 0.5, |t| {
        0.25 * (TAU * 200.0 * t).sin()
    });
    assert!(quiet.iter().all(|gain| *gain == 0.0));
    let loud = gains(&mut gate, &settings, 0.5, |t| 0.4 * (TAU * 200.0 * t).sin());
    assert!(loud[RATE as usize / 10..].iter().all(|gain| *gain > 0.99));
    let after = gains(&mut gate, &settings, 1.0, |_| 0.0);
    assert_eq!(after.last(), Some(&0.0), "shut for good, not fading on");
}

#[test]
fn amount_sets_how_far_the_gate_closes() {
    let mut gate = GateState::default();
    let shut = gains(&mut gate, &params(0.3, 0.6, 5.0, 50.0), 0.1, |_| 0.0);
    assert!(shut.iter().all(|gain| (gain - 0.4).abs() < 1.0e-6));
    let wide = gains(&mut gate, &params(0.3, 0.0, 5.0, 50.0), 0.1, |_| 0.0);
    assert!(wide.iter().all(|gain| *gain == 1.0));
}

/// A bass note fading through Threshold, with another tone beating against it, opens the gate
/// once and closes it once.
#[test]
fn a_fading_source_opens_and_closes_the_gate_once() {
    for hz in [45.0, 110.0, 1_000.0] {
        let mut gate = GateState::default();
        let mut turns = 0;
        for frame in 0..RATE * 3 {
            let t = frame as f32 / RATE as f32;
            let tone = (TAU * hz * t).sin() + 0.2 * (TAU * hz * 1.07 * t).sin();
            let was_open = gate.open;
            gate.follow(0.8 * (-2.0 * t).exp() * tone, 0.2, 1.0, 1.0, RATE);
            turns += u32::from(gate.open != was_open);
        }
        assert_eq!(turns, 2, "{hz} Hz");
    }
}

/// The gain moves by no more than its Attack or Release allows from one frame to the next, even
/// when the source stops dead or comes back mid-fade.
#[test]
fn opening_and_closing_never_jump() {
    let mut gate = GateState::default();
    let settings = params(0.1, 1.0, 2.0, 20.0);
    let output = gains(&mut gate, &settings, 1.0, |t| {
        if (t * 13.0).fract() < 0.4 {
            0.9
        } else {
            0.0
        }
    });
    let step = output
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0_f32, f32::max);
    assert!(step <= 1.0 / (0.002 * RATE as f32) + 1.0e-6, "{step}");
}

#[test]
fn a_broken_source_leaves_the_gate_working_and_silence_leaves_no_denormals() {
    let mut gate = GateState::default();
    for source in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1.0e30] {
        assert!(
            process_gate(&mut gate, 1.0, &params(0.1, 1.0, 1.0, 1.0), source, RATE).is_finite()
        );
    }
    for release_ms in [1.0, 5_000.0] {
        gains(&mut gate, &params(0.1, 1.0, 1.0, 1.0), 0.1, |_| 1.0);
        for _ in 0..RATE * 70 {
            gate.follow(0.0, 0.1, 1.0, release_ms, RATE);
            assert!(!gate.gain.is_subnormal() && !gate.peak.is_subnormal());
        }
        assert_eq!((gate.peak, gate.gain), (0.0, 0.0));
    }
}
