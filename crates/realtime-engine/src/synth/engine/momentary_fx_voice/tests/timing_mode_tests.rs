use super::super::{DubThrowParams, StutterParams, TranceGateParams};
use super::params;

const SAMPLE_RATE: u32 = 48_000;

#[test]
fn stutter_takes_a_fixed_rate_or_a_note_that_follows_the_tempo() {
    let fixed = StutterParams::from_map(&params(&[("rateHz", 8.0)]), SAMPLE_RATE);
    assert_eq!(fixed.segment_len, 6_000);
    for (bpm, expected) in [(120.0, 6_000), (60.0, 12_000)] {
        let note = StutterParams::from_map(
            &params(&[("ratePulses", 6.0), ("tempoBpm", bpm)]),
            SAMPLE_RATE,
        );
        assert_eq!(note.segment_len, expected, "{bpm} bpm");
    }
}

#[test]
fn trance_gate_takes_a_fixed_rate_or_a_note_that_follows_the_tempo() {
    let fixed =
        TranceGateParams::from_map(&params(&[("rateHz", 4.0), ("tempoBpm", 60.0)]), SAMPLE_RATE);
    assert_eq!(fixed.period, 12_000.0);
    let note = TranceGateParams::from_map(
        &params(&[("ratePulses", 6.0), ("tempoBpm", 60.0)]),
        SAMPLE_RATE,
    );
    assert_eq!(note.period, 12_000.0);
}

#[test]
fn dub_throw_takes_a_fixed_time_or_a_note_that_follows_the_tempo() {
    let fixed = DubThrowParams::from_map(&params(&[("delayMs", 250.0)]), SAMPLE_RATE);
    assert_eq!(fixed.delay_len, 12_000.0);
    let note = DubThrowParams::from_map(
        &params(&[("timePulses", 24.0), ("tempoBpm", 240.0)]),
        SAMPLE_RATE,
    );
    assert_eq!(note.delay_len, 12_000.0);
}
