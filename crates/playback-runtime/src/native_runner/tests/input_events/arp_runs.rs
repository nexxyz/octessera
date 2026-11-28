//! An Arp run is the notes Link delivers together on one instrument in one step: it spreads from
//! where its Delay lands them, a key let up cuts its own turns still to come, and Octaves adds
//! each note's octave copies before the mode orders the run.

use super::link_arp::{due, note_off, note_on, route};
use super::*;

fn arp_runner(mode: ArpMode, octaves: u8) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].link.arp.mode = mode;
    runner.layers[0].link.arp.octave_spread = octaves;
    runner.layers[0].link.arp.step_interval_steps = 1;
    runner
}

fn notes(events: &RoutedMusicalEvents) -> Vec<u8> {
    events
        .audio
        .iter()
        .filter_map(|event| match event {
            platform_core::MusicalEvent::NoteOn { note, .. } => Some(*note),
            _ => None,
        })
        .collect()
}

/// The notes of each step from the routing one on: what sounds at once, then `steps` more.
fn run_of(runner: &mut NativeRunner, chord: &[u8], steps: usize) -> Vec<Vec<u8>> {
    let mut played = vec![notes(&route(
        runner,
        chord.iter().map(|note| note_on(*note)).collect(),
    ))];
    played.extend((0..steps).map(|_| notes(&due(runner))));
    played
}

#[test]
fn a_delayed_run_spreads_from_where_it_lands() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner.layers[0].link.activate_timing.delay_steps = 2;

    let played = run_of(&mut runner, &[64, 60], 3);

    assert_eq!(played, [vec![], vec![], vec![60], vec![64]]);
}

/// Keys pressed again at every step, as a Hold Trig presses lit tiles, with an On Delay of 2:
/// each run lands two steps after its press and spreads from there, and no run cancels one still
/// waiting for its Delay, so every press sounds.
#[test]
fn presses_every_step_through_a_delay_of_two_all_sound() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner.layers[0].link.activate_timing.delay_steps = 2;

    let played = (0..4)
        .map(|_| {
            let at_once = notes(&route(&mut runner, vec![note_on(64), note_on(60)]));
            assert!(at_once.is_empty());
            notes(&due(&mut runner))
        })
        .collect::<Vec<_>>();

    assert_eq!(played, [vec![], vec![60], vec![64, 60], vec![64, 60]]);
}

#[test]
fn a_key_let_up_cuts_its_own_turns_still_to_come() {
    let mut runner = arp_runner(ArpMode::Up, 0);

    let first = notes(&route(
        &mut runner,
        vec![note_on(60), note_on(64), note_on(67)],
    ));
    route(&mut runner, vec![note_off(64)]);
    let rest = [notes(&due(&mut runner)), notes(&due(&mut runner))];

    assert_eq!(first, [60]);
    assert_eq!(rest, [vec![], vec![67]]);
}

/// A release landing on the step a turn of its key is due cuts that turn too.
#[test]
fn a_key_let_up_on_its_turns_step_cuts_that_turn() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner.layers[0].link.deactivate_timing.delay_steps = 1;

    route(&mut runner, vec![note_on(60), note_on(64)]);
    route(&mut runner, vec![note_off(64)]);

    assert_eq!(notes(&due(&mut runner)), Vec::<u8>::new());
    assert!(due(&mut runner).is_empty());
}

#[test]
fn octaves_extend_the_run_before_up_and_down_order_it() {
    let mut up = arp_runner(ArpMode::Up, 1);
    let mut down = arp_runner(ArpMode::Down, 1);

    let up = run_of(&mut up, &[64, 60, 67], 5).concat();
    let down = run_of(&mut down, &[64, 60, 67], 5).concat();

    assert_eq!(up, [60, 64, 67, 72, 76, 79]);
    assert_eq!(down, [79, 76, 72, 67, 64, 60]);
}

#[test]
fn octave_spread_keeps_each_notes_octaves_together() {
    let mut runner = arp_runner(ArpMode::OctaveSpread, 1);

    let played = run_of(&mut runner, &[64, 60], 3).concat();

    assert_eq!(played, [60, 72, 64, 76]);
}

#[test]
fn direct_chord_strike_and_strum_strike_the_octaves_with_their_notes() {
    for (mode, expected) in [
        (ArpMode::Direct, vec![vec![60, 64, 72, 76], vec![]]),
        (ArpMode::ChordStrike, vec![vec![60, 64, 72, 76], vec![]]),
        (ArpMode::Strum, vec![vec![64, 76], vec![60, 72]]),
    ] {
        let mut runner = arp_runner(mode, 1);

        let mut played = run_of(&mut runner, &[64, 60], 1);
        played[0].sort_unstable();

        assert_eq!(played, expected, "{mode:?}");
    }
}
