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

fn bind(runner: &mut NativeRunner, key: &str, value: Value) {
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
