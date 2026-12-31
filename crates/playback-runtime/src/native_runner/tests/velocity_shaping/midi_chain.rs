//! A MIDI slot's velocity runs the chain internal instruments do: its Velocity (a MIDI Inst.'s
//! row, a MIDI Drum tile's stamp) is what the base velocity sends, the tile's intensity or X/Y
//! Velocity moves it in proportion, and Vel Curve and Vel Scale shape it last; a Notes In key's own
//! velocity is its tile's intensity. With none of these set, every note goes out as before.

use super::super::midi_note_in::{keyboard_runner, midi, send_note, MIDI_SLOT};
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumPad;

fn set_menu(runner: &mut NativeRunner, key: &str, value: i32) {
    runner.menu.set_number_value_for_key(key, value);
    runner.apply_or_schedule_menu_key(key).unwrap();
}

fn sent_velocities(messages: &[RunnerMessage]) -> Vec<u8> {
    midi(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { velocity, .. } => Some(velocity),
            _ => None,
        })
        .collect()
}

fn tap(runner: &mut NativeRunner) -> Vec<u8> {
    let down = device_input(runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    device_input(runner, json!({ "type": "grid_release", "x": 2, "y": 3 }));
    sent_velocities(&down)
}

/// Layer 1 plays the MIDI slot live, its Velocity 100.
fn midi_inst_runner() -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.layers[0].link.activate.slot = MIDI_SLOT;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    runner
}

fn midi_scale() -> String {
    format!("instruments.{MIDI_SLOT}.velocityScalePct")
}

#[test]
fn a_midi_inst_sends_its_velocity_moved_by_intensity_lane_and_vel_scale() {
    let mut runner = midi_inst_runner();
    assert_eq!(tap(&mut runner), [100], "no dynamics: its Velocity");
    set_menu(&mut runner, "layers.0.link.intensity.offset", 24);
    assert_eq!(tap(&mut runner), [125], "intensity 120 of the base 96");
    let lane = runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::Velocity);
    (lane.enabled, lane.from, lane.to) = (true, 64, 64);
    assert_eq!(
        tap(&mut runner),
        [83],
        "the lane 64 at intensity 120, of 96"
    );
    set_menu(&mut runner, &midi_scale(), 50);
    assert_eq!(tap(&mut runner), [42], "Vel Scale last");
}

#[test]
fn a_midi_drum_sends_its_tile_velocity_moved_by_intensity_and_vel_scale() {
    let mut runner = midi_inst_runner();
    let drum = &mut runner.instruments[MIDI_SLOT];
    drum.kind = InstrumentType::MidiDrum;
    drum.midi_drum.settings.enabled = true;
    drum.midi_drum.assignments = vec![NativeMidiDrumPad {
        pad: Pad::of_tile(2, 3),
        note: 38,
        velocity: 90,
    }];
    runner.rebuild_menu();
    assert_eq!(tap(&mut runner), [90], "no dynamics: the tile's velocity");
    set_menu(&mut runner, "layers.0.link.intensity.offset", 24);
    assert_eq!(tap(&mut runner), [112], "intensity 120 of the base 96");
    set_menu(&mut runner, &midi_scale(), 50);
    assert_eq!(tap(&mut runner), [56], "Vel Scale last");
}

#[test]
fn a_notes_in_key_plays_as_its_tiles_intensity_under_vel_scale_on_every_slot() {
    for (slot, midi_out) in [(0, false), (MIDI_SLOT, true)] {
        let mut runner = keyboard_runner("keys");
        runner.layers[0].link.activate.slot = slot;
        runner.refresh_all_layer_links();
        runner.rebuild_menu();
        let played = |messages: &[RunnerMessage]| -> Vec<u8> {
            routed_events(messages, midi_out)
                .into_iter()
                .filter_map(|event| match event {
                    MusicalEvent::NoteOn { velocity, .. } => Some(velocity),
                    _ => None,
                })
                .collect()
        };
        let plain = if midi_out { 83 } else { 80 };
        assert_eq!(played(&send_note(&mut runner, [0x90, 60, 80])), [plain]);
        send_note(&mut runner, [0x80, 60, 0]);
        set_menu(
            &mut runner,
            &format!("instruments.{slot}.velocityScalePct"),
            50,
        );
        assert_eq!(
            played(&send_note(&mut runner, [0x90, 60, 80])),
            [plain.div_ceil(2)],
            "slot {slot}"
        );
    }
}
