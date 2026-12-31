//! A Link Bend lane's tile bend reaches the wire with its note: at the same offset as the note-on
//! and ahead of it, on a step, an Arp turn and a Delay copy alike.

use super::substep_delay::quantized_keys;
use super::*;
use realtime_engine::synth::BEND_MSB;

/// A quantized Keys layer on a Synth with Bend Range 12 whose Y Bend lane is on.
fn lane_runner() -> NativeRunner {
    let mut runner = quantized_keys();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].bend_range = 12;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::Y, LaneKind::Bend)
        .enabled = true;
    runner.rebuild_menu();
    runner
}

/// The engine events of the next `pulses` pulses, one list per offset they sound at.
fn offset_groups(runner: &mut NativeRunner, pulses: u32) -> Vec<Vec<MusicalEvent>> {
    let mut groups = vec![Vec::new()];
    for _ in 0..pulses {
        groups.push(Vec::new());
        for message in internal_pulses(runner, 1) {
            match message {
                RunnerMessage::SequencedOffset { .. } => groups.push(Vec::new()),
                RunnerMessage::MusicalEvents { events } => {
                    groups.last_mut().unwrap().extend(events);
                }
                _ => {}
            }
        }
    }
    groups
}

/// Asserts the first note-on's offset sends the slot's bend before it, and no earlier offset
/// sends a bend.
fn assert_bend_rides_with_its_note(groups: &[Vec<MusicalEvent>], what: &str) {
    let is_bend = |event: &MusicalEvent| {
        matches!(
            event,
            MusicalEvent::Cc {
                channel: 0,
                controller: BEND_MSB,
                ..
            }
        )
    };
    let note = groups
        .iter()
        .position(|group| {
            group
                .iter()
                .any(|event| matches!(event, MusicalEvent::NoteOn { .. }))
        })
        .unwrap_or_else(|| panic!("{what}: no note"));
    assert!(
        groups[..note].iter().flatten().all(|event| !is_bend(event)),
        "{what}: a bend went ahead of its note's offset"
    );
    let group = &groups[note];
    let bend = group.iter().position(is_bend);
    let on = group
        .iter()
        .position(|event| matches!(event, MusicalEvent::NoteOn { .. }));
    assert!(bend.is_some() && bend < on, "{what}: {group:?}");
}

#[test]
fn a_steps_lane_bend_goes_out_with_and_ahead_of_its_note() {
    let mut runner = lane_runner();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 7 }));
    assert_bend_rides_with_its_note(&offset_groups(&mut runner, 24), "step");
}

#[test]
fn an_arp_turns_lane_bend_goes_out_with_and_ahead_of_its_note() {
    let mut runner = lane_runner();
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.rebuild_menu();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 7 }));
    assert_bend_rides_with_its_note(&offset_groups(&mut runner, 48), "arp");
}

#[test]
fn a_delay_copys_lane_bend_goes_out_with_and_ahead_of_its_note() {
    let mut runner = lane_runner();
    runner.layers[0].link.stamp_every_tile("1/2", 0);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 7 }));
    let groups = offset_groups(&mut runner, 30);
    assert_bend_rides_with_its_note(&groups, "delay");
}
