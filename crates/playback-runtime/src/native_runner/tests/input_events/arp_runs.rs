//! An Arp run is the notes Link delivers together on one instrument in one step: it spreads from
//! where its Delay lands them and goes round again while its keys are down, a key let up leaves
//! it, and Octaves adds each note's octave copies before the mode orders the run.

use super::link_arp::{due, note_off, note_on, route};
use super::*;

pub(super) fn arp_runner(mode: ArpMode, octaves: u8) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.arp.mode = mode;
    runner.layers[0].link.arp.octave_spread = octaves;
    runner.layers[0].link.arp.step_interval_steps = 1;
    runner
}

pub(super) fn notes(events: &RoutedMusicalEvents) -> Vec<u8> {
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
pub(super) fn run_of(runner: &mut NativeRunner, chord: &[u8], steps: usize) -> Vec<Vec<u8>> {
    let mut played = vec![notes(&route(
        runner,
        chord.iter().map(|note| note_on(*note)).collect(),
    ))];
    played.extend((0..steps).map(|_| notes(&due(runner))));
    played
}

/// The notes each of the next `count` layer steps plays as the clock plays them, its Delays
/// landing inside it.
fn played_steps(runner: &mut NativeRunner, count: usize) -> Vec<Vec<u8>> {
    (0..count)
        .map(|_| {
            let pulses = runner.step_pulses_for_layer(0);
            let messages = internal_pulses(runner, pulses);
            musical_note_ons(&messages)
                .into_iter()
                .map(|(_, note)| note)
                .collect()
        })
        .collect()
}

#[test]
fn a_delayed_run_spreads_from_where_it_lands() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.activate_timing.delay = link_delay("1/2");

    let at_once = notes(&route(&mut runner, vec![note_on(64), note_on(60)]));

    assert!(at_once.is_empty());
    assert_eq!(played_steps(&mut runner, 3), [vec![60], vec![64], vec![60]]);
}

/// Keys pressed again at every step, as a Hold Trig presses lit tiles, with an On Delay of 1/2:
/// each run lands halfway into its step, where the run before waits with its turn, and the new
/// run's keys take that run's keys over, so every press sounds its run's first note.
#[test]
fn presses_every_step_through_a_delay_all_sound() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.activate_timing.delay = link_delay("1/2");

    let played = (0..4)
        .map(|_| {
            let at_once = notes(&route(&mut runner, vec![note_on(64), note_on(60)]));
            assert!(at_once.is_empty());
            played_steps(&mut runner, 1).concat()
        })
        .collect::<Vec<_>>();

    assert_eq!(played, [vec![60], vec![60], vec![60], vec![60]]);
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

/// A release landing, after its Off Delay, before the step a turn of its key is due cuts that
/// turn too, and the run goes on with the keys still down.
#[test]
fn a_key_let_up_before_its_turns_step_cuts_that_turn() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.deactivate_timing.delay = link_delay("1/2");

    route(&mut runner, vec![note_on(60), note_on(64)]);
    route(&mut runner, vec![note_off(64)]);

    assert_eq!(played_steps(&mut runner, 2), [vec![], vec![60]]);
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
        (
            ArpMode::Direct,
            vec![vec![60, 64, 72, 76], vec![60, 64, 72, 76]],
        ),
        (
            ArpMode::ChordStrike,
            vec![vec![60, 64, 72, 76], vec![60, 64, 72, 76]],
        ),
        (ArpMode::Strum, vec![vec![64, 76], vec![60, 72]]),
    ] {
        let mut runner = arp_runner(mode, 1);

        let mut played = run_of(&mut runner, &[64, 60], 1);
        for step in &mut played {
            step.sort_unstable();
        }

        assert_eq!(played, expected, "{mode:?}");
    }
}

#[test]
fn a_run_goes_round_while_its_keys_are_down() {
    let mut runner = arp_runner(ArpMode::Up, 0);

    let played = run_of(&mut runner, &[64, 60], 4);

    assert_eq!(played, [vec![60], vec![64], vec![60], vec![64], vec![60]]);
}

#[test]
fn a_key_let_up_leaves_its_run_and_the_last_one_up_ends_it() {
    let mut runner = arp_runner(ArpMode::Up, 0);

    let mut played = run_of(&mut runner, &[60, 64, 67], 0);
    route(&mut runner, vec![note_off(64)]);
    played.extend((0..3).map(|_| notes(&due(&mut runner))));
    route(&mut runner, vec![note_off(60), note_off(67)]);
    played.extend((0..3).map(|_| notes(&due(&mut runner))));

    assert_eq!(
        played,
        [vec![60], vec![], vec![67], vec![60], vec![], vec![], vec![]]
    );
    assert!(runner.link_arp.runs[0].is_empty());
}

#[test]
fn rotating_and_random_turn_the_run_anew_each_round() {
    let mut runner = arp_runner(ArpMode::Rotating, 0);

    let rotating = run_of(&mut runner, &[60, 64], 3).concat();

    assert_eq!(rotating, [60, 64, 64, 60]);
    let mut runner = arp_runner(ArpMode::Random, 0);
    let rounds = run_of(&mut runner, &[60, 64, 67], 3 * 40 - 1)
        .concat()
        .chunks(3)
        .map(<[u8]>::to_vec)
        .collect::<std::collections::BTreeSet<_>>();
    assert!(rounds.len() > 1, "{rounds:?}");
}

/// A One-Shot key whose Off row is at none is never let up, so its run goes round until Stop.
#[test]
fn a_run_with_no_note_off_goes_round_until_stop() {
    let mut runner = arp_runner(ArpMode::Up, 0);

    let played = run_of(&mut runner, &[60], 3);
    runner.reset_transport_position();

    assert_eq!(played, [vec![60], vec![60], vec![60], vec![60]]);
    assert!(runner.link_arp.runs[0].is_empty());
    assert!(due(&mut runner).is_empty());
}
