//! An edit while a run's keys are down leaves the run going round, and the run plays the layer's
//! Arp and X/Y lanes as they are when each round starts, from the menu or a binding alike.

use super::arp_runs::{arp_runner, notes, run_of};
use super::link_arp::{due, note_on, route};
use super::*;

/// What each note-on of `events` plays as (note, velocity, length).
fn turns(events: &RoutedMusicalEvents) -> Vec<(u8, u8, Option<u32>)> {
    events
        .audio
        .iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn {
                note,
                velocity,
                duration_ms,
                ..
            } => Some((*note, *velocity, *duration_ms)),
            _ => None,
        })
        .collect()
}

pub(super) fn bind(runner: &mut NativeRunner, key: &str, value: Value) {
    assert!(
        runner.apply_param_binding_value(key, value, &mut Default::default()),
        "{key}"
    );
}

/// An edit that leaves the Arp and the layer's routing alone, such as Note Preview or Scan Dir,
/// leaves a run whose keys are down going round.
#[test]
fn a_run_goes_round_through_a_note_preview_and_a_scan_dir_edit() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.menu.rebuild(runner.menu_config());

    let mut played = run_of(&mut runner, &[64, 60], 1);
    runner
        .edit_menu_key("layers.0.link.notePreview", 1)
        .unwrap();
    played.extend((0..2).map(|_| notes(&due(&mut runner))));
    runner
        .edit_menu_key("layers.0.link.scanDirection", 1)
        .unwrap();
    played.extend((0..2).map(|_| notes(&due(&mut runner))));

    assert_eq!(
        played,
        [vec![60], vec![64], vec![60], vec![64], vec![60], vec![64]]
    );
}

#[test]
fn a_held_run_plays_new_octaves_and_mode_from_the_menu_at_its_next_round() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner.menu.rebuild(runner.menu_config());

    let mut played = run_of(&mut runner, &[64, 60], 1);
    runner
        .edit_menu_key("layers.0.link.arp.octaveSpread", 1)
        .unwrap();
    runner.edit_menu_key("layers.0.link.arp.mode", 1).unwrap();
    assert_eq!(runner.layers[0].link.arp.mode, ArpMode::Down);
    played.extend((0..4).map(|_| notes(&due(&mut runner))));

    assert_eq!(
        played,
        [vec![60], vec![64], vec![76], vec![72], vec![64], vec![60]]
    );
}

#[test]
fn a_held_run_plays_new_octaves_from_a_binding_at_its_next_round() {
    let mut runner = arp_runner(ArpMode::Up, 0);

    let mut played = run_of(&mut runner, &[64, 60], 1);
    bind(&mut runner, "layers.0.link.arp.octaveSpread", json!(1));
    played.extend((0..4).map(|_| notes(&due(&mut runner))));

    assert_eq!(
        played,
        [vec![60], vec![64], vec![60], vec![64], vec![72], vec![76]]
    );
}

#[test]
fn length_and_gate_edits_play_from_the_next_round() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    runner.layers[0].link.arp.note_length_ms = 200;
    runner.layers[0].link.arp.gate_pct = 50;
    runner.menu.rebuild(runner.menu_config());

    let mut played = turns(&route(&mut runner, vec![note_on(60)]));
    runner
        .edit_menu_key("layers.0.link.arp.gatePct", 50)
        .unwrap();
    played.extend(turns(&due(&mut runner)));
    bind(&mut runner, "layers.0.link.arp.noteLengthMs", json!(400));
    played.extend(turns(&due(&mut runner)));

    assert_eq!(
        played,
        [
            (60, 96, Some(100)),
            (60, 96, Some(200)),
            (60, 96, Some(400))
        ]
    );
}

#[test]
fn a_held_run_plays_the_layers_x_velocity_as_it_is_at_each_round() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    let lane = &mut runner.layers[0].link.x_velocity;
    lane.enabled = true;
    (lane.from, lane.to) = (100, 100);

    let mut played = turns(&route(&mut runner, vec![note_on(60)]));
    bind(&mut runner, "layers.0.link.x.velocity.from", json!(40));
    played.extend(turns(&due(&mut runner)));

    let velocities = played.iter().map(|turn| turn.1).collect::<Vec<_>>();
    assert_eq!(velocities, [100, 40]);
}

/// Each turn of a later round sends its tile's X filter cutoff as the lane is then, before the
/// note.
#[test]
fn a_held_runs_turns_send_the_layers_x_filter_as_it_is_at_each_round() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    let lane = &mut runner.layers[0].link.x_filter_cutoff;
    lane.enabled = true;
    (lane.from, lane.to) = (10, 10);

    route(&mut runner, vec![note_on(60)]);
    bind(&mut runner, "layers.0.link.x.filterCutoff.from", json!(90));
    let turn = due(&mut runner).audio;

    assert!(
        matches!(
            turn[..],
            [
                MusicalEvent::Cc {
                    controller: 74,
                    value: 90,
                    ..
                },
                MusicalEvent::NoteOn { note: 60, .. }
            ]
        ),
        "{turn:?}"
    );
}

/// Routes note-ons of `notes` from tiles on row 0 at the columns paired with them.
pub(super) fn route_from_columns(
    runner: &mut NativeRunner,
    notes: &[(u8, usize)],
) -> RoutedMusicalEvents {
    routed_from_columns(runner, notes).sounded(&runner.instruments)
}

/// What routing note-ons of `notes` from tiles on row 0 at their columns plays, still to sound.
pub(super) fn routed_from_columns(
    runner: &mut NativeRunner,
    notes: &[(u8, usize)],
) -> RoutedMusicalEvents {
    let intents = notes
        .iter()
        .map(|&(_, x)| {
            Some(platform_core::TileTriggerIntent {
                x,
                y: 0,
                degree: 0,
                kind: platform_core::TileTriggerKind::Activate,
            })
        })
        .collect::<Vec<_>>();
    runner
        .route_events_with_link_timing(
            0,
            super::super::super::algorithm::LinkRoutingInput {
                events: notes.iter().map(|&(note, _)| note_on(note)).collect(),
                event_intents: &intents,
                transpose_offset: 0,
            },
        )
        .unwrap()
}

/// The X filter cutoffs and note-ons `events` send, in order.
fn cutoffs_and_notes(events: &RoutedMusicalEvents) -> Vec<String> {
    events
        .audio
        .iter()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                controller: 74,
                value,
                ..
            } => Some(format!("cc{value}")),
            MusicalEvent::NoteOn { note, .. } => Some(format!("+{note}")),
            _ => None,
        })
        .collect()
}

/// Every turn sends its own tile's filter right before its note, the first one at landing too,
/// and nothing goes out twice.
#[test]
fn every_turn_sends_its_own_tiles_x_filter_right_before_its_note() {
    let mut runner = arp_runner(ArpMode::Up, 0);
    let lane = &mut runner.layers[0].link.x_filter_cutoff;
    lane.enabled = true;
    (lane.from, lane.to) = (0, 70);

    let mut played = cutoffs_and_notes(&route_from_columns(&mut runner, &[(60, 0), (64, 7)]));
    played.extend(cutoffs_and_notes(&due(&mut runner)));

    assert_eq!(played, ["cc0", "+60", "cc70", "+64"]);
}

/// A note's Octaves copies struck together send its tile's filter once.
#[test]
fn octaves_copies_struck_together_send_their_tiles_filter_once() {
    let mut runner = arp_runner(ArpMode::ChordStrike, 1);
    let lane = &mut runner.layers[0].link.x_filter_cutoff;
    lane.enabled = true;
    (lane.from, lane.to) = (30, 30);

    let mut played = cutoffs_and_notes(&route_from_columns(&mut runner, &[(60, 0)]));
    played.extend(cutoffs_and_notes(&due(&mut runner)));

    assert_eq!(played, ["cc30", "+60", "+72", "cc30", "+60", "+72"]);
}

/// A Step edit mid-round leaves the round it is in alone and spaces the next one.
#[test]
fn a_step_edit_takes_effect_at_the_next_round() {
    let mut runner = arp_runner(ArpMode::Up, 0);

    let mut played = run_of(&mut runner, &[60, 64, 67], 0);
    bind(&mut runner, "layers.0.link.arp.stepIntervalSteps", json!(2));
    played.extend((0..5).map(|_| notes(&due(&mut runner))));

    assert_eq!(
        played,
        [vec![60], vec![64], vec![67], vec![60], vec![], vec![64]]
    );
}

/// Strum with Octaves strikes a note's copies at one offset: its tile's filter goes out once.
#[test]
fn strum_octaves_copies_send_their_tiles_filter_once() {
    let mut runner = arp_runner(ArpMode::Strum, 1);
    let lane = &mut runner.layers[0].link.x_filter_cutoff;
    lane.enabled = true;
    (lane.from, lane.to) = (0, 70);

    let mut played = cutoffs_and_notes(&route_from_columns(&mut runner, &[(60, 0), (64, 7)]));
    played.extend(cutoffs_and_notes(&due(&mut runner)));

    assert_eq!(played, ["cc0", "+60", "+72", "cc70", "+64", "+76"]);
}
