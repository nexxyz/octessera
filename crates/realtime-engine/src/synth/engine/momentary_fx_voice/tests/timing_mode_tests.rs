use super::super::{
    DubThrowParams, DubThrowVoice, StutterParams, StutterVoice, SyncedLen, TranceGateParams,
    TranceGateVoice,
};
use super::params;

const SAMPLE_RATE: u32 = 48_000;

/// A voice's params as (key, value) pairs.
type Pairs = &'static [(&'static str, f64)];

#[test]
fn stutter_takes_a_fixed_rate_or_a_note_that_follows_the_tempo() {
    let fixed = StutterParams::from_map(&params(&[("rateHz", 8.0)]), SAMPLE_RATE);
    assert_eq!(fixed.segment, SyncedLen::Frames(6_000.0));
    let note = StutterParams::from_map(&params(&[("ratePulses", 6.0)]), SAMPLE_RATE);
    assert_eq!(note.segment, SyncedLen::Pulses(6.0));
    for (bpm, expected) in [(120.0, 6_000), (60.0, 12_000)] {
        let mut voice = StutterVoice::new(note, SAMPLE_RATE);
        voice.follow_tempo(bpm);
        assert_eq!(voice.segment_len, expected, "{bpm} bpm");
        let mut fixed = StutterVoice::new(fixed, SAMPLE_RATE);
        fixed.follow_tempo(bpm);
        assert_eq!(fixed.segment_len, 6_000, "{bpm} bpm");
    }
}

#[test]
fn trance_gate_takes_a_fixed_rate_or_a_note_that_follows_the_tempo() {
    let fixed = TranceGateParams::from_map(&params(&[("rateHz", 4.0)]), SAMPLE_RATE);
    let note = TranceGateParams::from_map(&params(&[("ratePulses", 6.0)]), SAMPLE_RATE);
    for params in [fixed, note] {
        let mut voice = TranceGateVoice::new(params, SAMPLE_RATE);
        voice.follow_tempo(60.0);
        assert_eq!(voice.period, 12_000.0);
    }
}

#[test]
fn dub_throw_takes_a_fixed_time_or_a_note_that_follows_the_tempo() {
    let fixed = DubThrowParams::from_map(&params(&[("delayMs", 250.0)]), SAMPLE_RATE);
    let note = DubThrowParams::from_map(&params(&[("timePulses", 24.0)]), SAMPLE_RATE);
    for params in [fixed, note] {
        let mut voice = DubThrowVoice::new(params, SAMPLE_RATE);
        voice.follow_tempo(240.0);
        assert_eq!(voice.delay_len, 12_000.0);
    }
}

/// A Rate or Time in note values at a steady 120 BPM renders bit-identical to its fixed twin,
/// with the voice told the tempo every block as the engine does.
#[test]
fn a_note_at_a_steady_tempo_renders_exactly_as_its_fixed_twin() {
    use super::super::super::render_momentary_fx::process_momentary_fx_states;
    use super::{sine, state, TARGET};
    let twins: [(&str, Pairs, Pairs); 7] = [
        ("stutter", &[("ratePulses", 6.0)], &[("rateHz", 8.0)]),
        ("trance_gate", &[("ratePulses", 6.0)], &[("rateHz", 8.0)]),
        ("dub_throw", &[("timePulses", 24.0)], &[("delayMs", 500.0)]),
        (
            "filter_sweep",
            &[("sweepInPulses", 96.0)],
            &[("sweepInMs", 2_000.0)],
        ),
        (
            "hp_riser",
            &[("sweepInPulses", 96.0)],
            &[("sweepInMs", 2_000.0)],
        ),
        ("tape_stop", &[("stopPulses", 24.0)], &[("stopMs", 500.0)]),
        ("reverse", &[("lengthPulses", 12.0)], &[("lengthMs", 250.0)]),
    ];
    for (fx_type, note, fixed) in twins {
        let mut synced = state(fx_type, &params(note));
        let mut twin = state(fx_type, &params(fixed));
        for frame in 0..SAMPLE_RATE as usize * 2 {
            if frame % 128 == 0 {
                synced[0].voice.follow_tempo(120.0);
            }
            let x = sine(frame, 220.0);
            let a = process_momentary_fx_states(&mut synced, TARGET, x, x, None);
            let b = process_momentary_fx_states(&mut twin, TARGET, x, x, None);
            assert_eq!(
                (a.0.to_bits(), a.1.to_bits()),
                (b.0.to_bits(), b.1.to_bits()),
                "{fx_type} at frame {frame}"
            );
        }
    }
}

/// A fixed Rate or Time renders bit-identical whatever the tempo clock does: a tempo change
/// every block leaves it alone.
#[test]
fn a_fixed_rate_or_time_ignores_tempo_changes() {
    use super::super::super::render_momentary_fx::process_momentary_fx_states;
    use super::{sine, state, TARGET};
    for (fx_type, fixed) in [
        ("stutter", ("rateHz", 7.0)),
        ("trance_gate", ("rateHz", 7.0)),
        ("dub_throw", ("delayMs", 333.0)),
        ("filter_sweep", ("sweepInMs", 1_333.0)),
        ("hp_riser", ("sweepInMs", 1_333.0)),
        ("tape_stop", ("stopMs", 333.0)),
        ("reverse", ("lengthMs", 333.0)),
    ] {
        let mut moving = state(fx_type, &params(&[fixed]));
        let mut steady = state(fx_type, &params(&[fixed]));
        for frame in 0..SAMPLE_RATE as usize * 2 {
            if frame % 128 == 0 {
                moving[0]
                    .voice
                    .follow_tempo(60.0 + (frame / 128 % 7) as f32 * 13.0);
            }
            let x = sine(frame, 220.0);
            let a = process_momentary_fx_states(&mut moving, TARGET, x, x, None);
            let b = process_momentary_fx_states(&mut steady, TARGET, x, x, None);
            assert_eq!(
                (a.0.to_bits(), a.1.to_bits()),
                (b.0.to_bits(), b.1.to_bits()),
                "{fx_type} at frame {frame}"
            );
        }
    }
}

/// A 1/16 Dub Throw pressed at 240 BPM starts on the 240 BPM Time; from the 120 BPM one its
/// first echo would come late on a glide still under way.
#[test]
fn a_dub_throw_pressed_off_120_starts_on_its_tempo_time() {
    use super::super::super::render_momentary_fx::process_momentary_fx_states;
    use super::{state, TARGET};
    let mut states = state(
        "dub_throw",
        &params(&[("timePulses", 6.0), ("mixPct", 100.0), ("tempoBpm", 240.0)]),
    );
    let echo = (0..6_000)
        .map(|frame| {
            let x = if frame == 300 { 1.0 } else { 0.0 };
            process_momentary_fx_states(&mut states, TARGET, x, x, None).0
        })
        .skip(301)
        .position(|x| x.abs() > 0.1);
    assert_eq!(echo.map(|frames| frames + 301), Some(3_300));
}
