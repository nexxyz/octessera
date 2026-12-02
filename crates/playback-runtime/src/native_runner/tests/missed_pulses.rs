//! A clock read that catches up more than a beat, as a long stall of the runtime loop brings it:
//! its pulses before its last still move everything on and play their releases, but strike
//! nothing.

use super::catch_up_order::ON_OFF;
use super::scan_events::{scan_runner, set_actions};
use super::*;

/// Layer 0 strikes a Hold note on alternate 1/16 steps and ends it on the steps between, with
/// Retrig 3, so each pulse step has presses and releases to play.
fn striking_runner() -> NativeRunner {
    let mut runner = scan_runner("hold", &[0, 2, 4, 6]);
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.activate_timing.retrigger_count = 3;
    runner
}

/// When after the read's stamp each note-on sounds, in pulses.
fn note_on_pulses(runner: &NativeRunner, messages: &[RunnerMessage]) -> Vec<f64> {
    let pulse_nanos = 60e9 / (24.0 * runner.clock_bpm());
    let mut at = 0;
    let mut pulses = Vec::new();
    for message in messages {
        match message {
            RunnerMessage::SequencedOffset { nanos } => at = *nanos,
            RunnerMessage::MusicalEvents { events } => pulses.extend(
                events
                    .iter()
                    .filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
                    .map(|_| at as f64 / pulse_nanos),
            ),
            _ => {}
        }
    }
    pulses
}

/// A 2 s stall at 120 BPM reaches the runner as one read of 96 pulses: nothing before its last
/// pulse strikes, the steps after it strike as after 96 pulses read one at a time, and every
/// key ends.
#[test]
fn a_stall_of_two_seconds_resumes_in_time_without_a_burst_of_old_notes() {
    let mut stalled = striking_runner();
    let mut steady = striking_runner();
    assert_eq!(stalled.clock_bpm(), 120.0);
    let messages = internal_pulses(&mut stalled, 96);
    let struck = note_on_pulses(&stalled, &messages);
    assert!(struck.iter().all(|pulse| *pulse >= 95.0), "{struck:?}");
    for _ in 0..96 {
        internal_pulses(&mut steady, 1);
    }
    let after = |runner: &mut NativeRunner| {
        let struck: Vec<_> = (0..48)
            .map(|_| {
                let events = routed_events(&internal_pulses(runner, 1), false);
                let ons = events.into_iter();
                ons.filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(struck.iter().any(|ons| !ons.is_empty()));
        (struck, runner.held_keys.held_count())
    };
    assert_eq!(after(&mut stalled), after(&mut steady));
    stalled.send(HostMessage::TransportStop).unwrap();
    assert_eq!(stalled.held_keys.held_count(), 0);
}

/// A read of a beat, as a stall under a beat brings it, still plays every note it holds.
#[test]
fn a_stall_under_a_beat_still_plays_every_note() {
    let mut stalled = striking_runner();
    let mut steady = striking_runner();
    let batched = routed_events(&internal_pulses(&mut stalled, 25), false);
    let one_by_one: Vec<_> = (0..25)
        .flat_map(|_| routed_events(&internal_pulses(&mut steady, 1), false))
        .collect();
    assert!(batched
        .iter()
        .any(|event| matches!(event, MusicalEvent::NoteOn { .. })));
    assert_eq!(batched, one_by_one);
}
