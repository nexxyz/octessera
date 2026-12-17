use super::super::{
    DubThrowParams, DubThrowVoice, MomentaryFxVoice, OctaveSweepParams, ReverseParams,
    ReverseVoice, StutterParams, StutterVoice, SyncedLen, TapeStopParams, TapeStopVoice,
    TranceGateParams, TranceGateVoice,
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

/// Tape Stop's Stop and Start, Reverse's Length and the sweeps' Sweep In and Out in note values
/// follow the tempo, each clamped to its fixed row's range as a note Delay is.
#[test]
fn play_fx_lengths_in_note_values_follow_the_tempo_within_their_ranges() {
    let tape = TapeStopParams::from_map(
        &params(&[("stopPulses", 24.0), ("startPulses", 96.0)]),
        SAMPLE_RATE,
    );
    assert_eq!(tape.stop, SyncedLen::Pulses(24.0));
    let mut tape = TapeStopVoice::new(tape, SAMPLE_RATE);
    tape.follow_tempo(120.0);
    assert_eq!(tape.steps, (1.0 / 24_000.0, 1.0 / 96_000.0));
    tape.follow_tempo(60.0);
    assert_eq!(
        tape.steps,
        (1.0 / 48_000.0, 1.0 / 96_000.0),
        "Start stops at 2 s"
    );

    let reverse = |pulses: f64, bpm: f32| {
        let params = ReverseParams::from_map(&params(&[("lengthPulses", pulses)]), SAMPLE_RATE);
        let mut voice = ReverseVoice::new(params, SAMPLE_RATE);
        voice.follow_tempo(bpm);
        voice.window_len
    };
    assert_eq!(reverse(12.0, 120.0), 12_000, "1/8 at 120");
    assert_eq!(reverse(12.0, 60.0), 24_000);
    assert_eq!(reverse(2.0, 240.0), 2_400, "1/32T clamps to 50 ms");
    assert_eq!(reverse(24.0, 40.0), 48_000, "1/4 at 40 clamps to 1 s");

    let sweep = |fx_type: &str, pulses: f64, bpm: f32| {
        let mut states = super::state(fx_type, &params(&[("sweepInPulses", pulses)]));
        states[0].voice.follow_tempo(bpm);
        match &states[0].voice {
            MomentaryFxVoice::FilterSweep(voice) => voice.sweep.steps.0,
            MomentaryFxVoice::HpRiser(voice) => voice.sweep.steps.0,
            _ => panic!("a sweep"),
        }
    };
    assert_eq!(sweep("filter_sweep", 96.0, 120.0), 1.0 / 96_000.0);
    assert_eq!(
        sweep("filter_sweep", 96.0, 60.0),
        1.0 / 144_000.0,
        "3 s at most"
    );
    assert_eq!(
        sweep("hp_riser", 384.0, 40.0),
        1.0 / 384_000.0,
        "4/1 stops at 8 s"
    );
    assert_eq!(sweep("hp_riser", 2.0, 240.0), 1.0 / 1_000.0);
    let filter = OctaveSweepParams::filter_sweep(&params(&[("sweepOutPulses", 12.0)]), SAMPLE_RATE);
    assert_eq!(filter.sweep_out, SyncedLen::Pulses(12.0));
    assert_eq!(
        filter.sweep_in,
        SyncedLen::Frames(9_600.0),
        "the ms default"
    );
}

/// The frames a sweep of `fx_type` in note values takes to reach its target, told the tempo
/// every block as the engine does: `bpm` until `change_at`, then `then_bpm`; and the largest step
/// of its position between two frames.
fn sweep_arrival(
    fx_type: &str,
    pulses: f64,
    (bpm, change_at, then_bpm): (f32, usize, f32),
) -> (usize, f32) {
    use super::super::super::render_momentary_fx::process_momentary_fx_states;
    use super::{state, TARGET};
    let mut states = state(fx_type, &params(&[("sweepInPulses", pulses)]));
    let pos = |voice: &MomentaryFxVoice| match voice {
        MomentaryFxVoice::FilterSweep(voice) => voice.sweep.pos,
        MomentaryFxVoice::HpRiser(voice) => voice.sweep.pos,
        _ => panic!("a sweep"),
    };
    let mut last = 0.0;
    let mut largest_step = 0.0_f32;
    for frame in 0..SAMPLE_RATE as usize * 10 {
        if frame % 128 == 0 {
            let tempo = if frame < change_at { bpm } else { then_bpm };
            states[0].voice.follow_tempo(tempo);
        }
        let _ = process_momentary_fx_states(&mut states, TARGET, 0.1, 0.1, None);
        let now = pos(&states[0].voice);
        largest_step = largest_step.max(now - last);
        last = now;
        if now >= 1.0 {
            return (frame + 1, largest_step);
        }
    }
    panic!("{fx_type} never reached its target");
}

#[test]
fn a_whole_note_filter_sweep_at_120_reaches_its_target_in_two_seconds() {
    let (frames, _) = sweep_arrival("filter_sweep", 96.0, (120.0, usize::MAX, 120.0));
    assert!(frames.abs_diff(96_000) <= 128, "{frames}");
}

/// A held HP Riser whose Sweep In is a note value goes on from where it is at the new tempo's
/// speed: a quarter of a 1/1 at 120 BPM, then the other three quarters at 60. The position adds
/// up in f32, as a fixed Sweep In's does, so a long sweep lands within a percent.
#[test]
fn a_held_hp_riser_follows_a_tempo_change_from_where_it_is() {
    let (frames, largest_step) = sweep_arrival("hp_riser", 96.0, (120.0, 24_064, 60.0));
    let expected = 24_064 + (96_000 - 24_064) * 2;
    assert!(frames.abs_diff(expected) <= expected / 100, "{frames}");
    assert!(largest_step <= 1.0 / 96_000.0 + f32::EPSILON, "no jump");
}
