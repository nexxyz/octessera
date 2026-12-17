//! The Play FX lengths set in note values (the sweeps' Sweep In and Out, Tape Stop's Stop and
//! Start, Reverse's Length) follow the tempo clock, each clamped to its ms row's range as a note
//! Delay is, and a held effect goes on through a tempo change without a jump.

use super::super::super::render_momentary_fx::process_momentary_fx_states;
use super::super::{
    prepare_voice_update, MomentaryFxVoice, OctaveSweepParams, SyncedLen, TapeStopParams,
    TapeStopVoice,
};
use super::{max_step, params, sine, state, TARGET};

const SAMPLE_RATE: u32 = 48_000;
const BLOCK: usize = 128;

/// Whether `frames` lands within a percent of `expected`: a long length adds up its steps in
/// f32, as a fixed one does.
fn near(frames: usize, expected: usize) -> bool {
    frames.abs_diff(expected) <= (expected / 100).max(BLOCK)
}

#[test]
fn a_note_value_is_sent_as_pulses_and_an_ms_value_as_frames() {
    let tape = TapeStopParams::from_map(&params(&[("stopPulses", 24.0)]), SAMPLE_RATE);
    assert_eq!(tape.stop, SyncedLen::Pulses(24.0));
    assert_eq!(tape.start, SyncedLen::Frames(14_400.0), "the ms default");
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
    let mut states = state(fx_type, &params(&[("sweepInPulses", pulses)]));
    let pos = |voice: &MomentaryFxVoice| match voice {
        MomentaryFxVoice::FilterSweep(voice) => voice.sweep.pos,
        MomentaryFxVoice::HpRiser(voice) => voice.sweep.pos,
        _ => panic!("a sweep"),
    };
    let mut last = 0.0;
    let mut largest_step = 0.0_f32;
    for frame in 0..SAMPLE_RATE as usize * 10 {
        if frame % BLOCK == 0 {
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
    assert!(frames.abs_diff(96_000) <= BLOCK, "{frames}");
}

/// A note longer or shorter than the ms row allows sweeps at that row's end.
#[test]
fn a_sweep_note_past_its_range_sweeps_at_the_range_end() {
    let steady = |fx_type, pulses, bpm| sweep_arrival(fx_type, pulses, (bpm, usize::MAX, bpm)).0;
    let frames = steady("filter_sweep", 96.0, 60.0);
    assert!(near(frames, 144_000), "a 1/1 at 60 stops at 3 s: {frames}");
    let frames = steady("hp_riser", 384.0, 40.0);
    assert!(near(frames, 384_000), "a 4/1 at 40 stops at 8 s: {frames}");
    let frames = steady("hp_riser", 2.0, 240.0);
    assert!(near(frames, 1_000), "a 1/32T at 240: {frames}");
}

/// A held HP Riser whose Sweep In is a note value goes on from where it is at the new tempo's
/// speed: a quarter of a 1/1 at 120 BPM, then the other three quarters at 60.
#[test]
fn a_held_hp_riser_follows_a_tempo_change_from_where_it_is() {
    let (frames, largest_step) = sweep_arrival("hp_riser", 96.0, (120.0, 24_064, 60.0));
    assert!(near(frames, 24_064 + (96_000 - 24_064) * 2), "{frames}");
    assert!(largest_step <= 1.0 / 96_000.0 + f32::EPSILON, "no jump");
}

/// The frames a tape takes to stop while held, and to spin back up and hand back to the dry
/// signal after release, told `bpm` every block.
fn tape_arrivals(params: TapeStopParams, bpm: f32) -> (usize, usize) {
    let mut voice = TapeStopVoice::new(params, SAMPLE_RATE);
    let mut stopped = None;
    for frame in 0..SAMPLE_RATE as usize * 10 {
        if frame % BLOCK == 0 {
            voice.follow_tempo(bpm);
        }
        let (left, _) = voice.process(0.5, 0.5);
        match stopped {
            None if left == 0.0 => {
                stopped = Some(frame);
                voice.release();
            }
            Some(at) if voice.finished() => return (at, frame - at),
            _ => {}
        }
    }
    panic!("the tape never stopped and started again");
}

#[test]
fn a_tape_stop_in_note_values_stops_and_starts_at_the_tempo() {
    let tape = TapeStopParams::from_map(
        &params(&[("stopPulses", 24.0), ("startPulses", 96.0)]),
        SAMPLE_RATE,
    );
    let handoff = SAMPLE_RATE as usize / 100;
    let (stop, start) = tape_arrivals(tape, 120.0);
    assert!(near(stop, 24_000), "a 1/4 at 120: {stop}");
    assert!(near(start, 96_000 + handoff), "Start stops at 2 s: {start}");
    let (stop, _) = tape_arrivals(tape, 60.0);
    assert!(near(stop, 48_000), "a 1/4 at 60: {stop}");
}

/// A held Reverse at Mix 100: the input frames and what it sounds, told `bpm` every block until
/// `change_at` and `then_bpm` after it, with an optional Length update at `change_at`.
fn held_reverse(
    length: (&str, f64),
    (bpm, change_at, then_bpm): (f32, usize, f32),
    update: Option<(&str, f64)>,
) -> Vec<(f32, f32)> {
    let mut states = state("reverse", &params(&[length, ("mixPct", 100.0)]));
    (0..SAMPLE_RATE as usize * 2)
        .map(|frame| {
            if frame % BLOCK == 0 {
                states[0]
                    .voice
                    .follow_tempo(if frame < change_at { bpm } else { then_bpm });
            }
            if frame == change_at {
                if let Some(next) = update {
                    let next = params(&[next, ("mixPct", 100.0)]);
                    let update = prepare_voice_update(states[0].kind, 1, &next, SAMPLE_RATE);
                    let _ = states[0].voice.apply_update(update);
                }
            }
            let x = sine(frame, 220.0);
            (
                x,
                process_momentary_fx_states(&mut states, TARGET, x, x, None).0,
            )
        })
        .collect()
}

/// The frame a held Reverse first sounds backwards: after it captured one Length.
fn first_reversed(frames: &[(f32, f32)]) -> usize {
    frames
        .iter()
        .position(|(dry, out)| dry != out)
        .expect("the reverse sounds")
}

#[test]
fn a_reverse_length_in_note_values_follows_the_tempo_within_its_range() {
    let first =
        |pulses, bpm| first_reversed(&held_reverse(("lengthPulses", pulses), (bpm, 0, bpm), None));
    assert_eq!(first(12.0, 120.0), 12_000, "a 1/8 at 120");
    assert_eq!(first(12.0, 60.0), 24_000);
    assert_eq!(first(2.0, 240.0), 2_400, "a 1/32T clamps to 50 ms");
    assert_eq!(first(24.0, 40.0), 48_000, "a 1/4 at 40 clamps to 1 s");
}

/// A held Reverse whose Length grows mid-window, by a tempo change on a note value or by a
/// turned ms Length, plays that window out at the Length it began with and the next at the new
/// one: it never falls back to the dry sound, and steps no further than a steady one.
#[test]
fn a_held_reverse_plays_its_window_out_when_the_length_grows() {
    let steady = held_reverse(("lengthPulses", 12.0), (120.0, 0, 120.0), None);
    let start = first_reversed(&steady) + 1;
    let outputs = |frames: &[(f32, f32)]| frames.iter().map(|(_, out)| *out).collect::<Vec<_>>();
    let bound = max_step(&outputs(&steady[start..])) * 1.5 + 1.0e-3;
    let changed = [
        held_reverse(("lengthPulses", 12.0), (120.0, 18_000, 119.0), None),
        held_reverse(
            ("lengthMs", 250.0),
            (120.0, 18_000, 120.0),
            Some(("lengthMs", 300.0)),
        ),
    ];
    for frames in changed {
        assert_eq!(first_reversed(&frames), start - 1);
        let dry = frames[start..].iter().position(|(dry, out)| dry == out);
        assert_eq!(dry, None, "a frame fell back to dry");
        let step = max_step(&outputs(&frames[start..]));
        assert!(step <= bound, "step {step} exceeds {bound}");
    }
}
