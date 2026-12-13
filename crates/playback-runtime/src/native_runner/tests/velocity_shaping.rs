//! Velocity reaches every note through one chain on every path: the base velocity or the tile's
//! stamp level, the X/Y Velocity lane replacing it scaled by that level, the pad level or a MIDI
//! slot's own velocity, and Vel Curve and Vel Scale last.

use super::*;
use crate::native_runner::note_stamps::{NoteMode, NoteStamp, StampLevel};
use platform_core::MusicalEvent;

mod midi_chain;

fn synth_keys() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner
}

fn set_menu(runner: &mut NativeRunner, key: &str, value: Value) {
    match value {
        Value::Number(number) => {
            let number = i32::try_from(number.as_i64().unwrap()).unwrap();
            runner.menu.set_number_value_for_key(key, number);
        }
        Value::String(choice) => {
            runner.menu.set_enum_value_for_key(key, &choice);
        }
        _ => unreachable!(),
    }
    runner.apply_or_schedule_menu_key(key).unwrap();
}

/// The velocity of the note a finger tap on (`x`, `y`) plays at once.
fn tapped_velocity(runner: &mut NativeRunner, x: usize, y: usize) -> u8 {
    let messages = device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
    routed_events(&messages, false)
        .into_iter()
        .find_map(|event| match event {
            MusicalEvent::NoteOn { velocity, .. } => Some(velocity),
            _ => None,
        })
        .expect("a live press plays a note")
}

#[test]
fn live_presses_take_vel_curve_and_vel_scale() {
    let mut runner = synth_keys();
    assert_eq!(tapped_velocity(&mut runner, 2, 3), 96);
    set_menu(&mut runner, "sound.velocityScalePct", json!(50));
    assert_eq!(tapped_velocity(&mut runner, 2, 3), 48);
    set_menu(&mut runner, "sound.velocityCurve", json!("hard"));
    assert_eq!(tapped_velocity(&mut runner, 2, 3), 36);
}

#[test]
fn an_x_velocity_lane_replaces_the_base_scaled_by_the_stamp_level_then_vel_scale() {
    let mut runner = synth_keys();
    let lane = &mut runner.layers[0].link.x.velocity;
    (lane.enabled, lane.from, lane.to) = (true, 100, 100);
    assert_eq!(tapped_velocity(&mut runner, 2, 3), 100, "the lane");

    let stamps = &mut runner.layers[0].link.note_stamps;
    stamps.mode = NoteMode::Stamp;
    stamps.tiles[3 * GRID_WIDTH + 2] = Some(NoteStamp {
        note: 60,
        level: StampLevel::High,
    });
    assert_eq!(
        tapped_velocity(&mut runner, 2, 3),
        94,
        "High 120 scales 100"
    );

    set_menu(&mut runner, "sound.velocityScalePct", json!(50));
    assert_eq!(tapped_velocity(&mut runner, 2, 3), 47, "Vel Scale last");
}

#[test]
fn a_notes_in_key_on_an_internal_slot_takes_vel_scale() {
    let mut runner = super::midi_note_in::keyboard_runner("keys");
    let velocity = |messages: &[RunnerMessage]| {
        routed_events(messages, false)
            .into_iter()
            .find_map(|event| match event {
                MusicalEvent::NoteOn { velocity, .. } => Some(velocity),
                _ => None,
            })
    };
    let send = super::midi_note_in::send_note;
    assert_eq!(velocity(&send(&mut runner, [0x90, 60, 80])), Some(80));
    send(&mut runner, [0x80, 60, 0]);
    set_menu(&mut runner, "sound.velocityScalePct", json!(50));
    assert_eq!(velocity(&send(&mut runner, [0x90, 60, 80])), Some(40));
}
