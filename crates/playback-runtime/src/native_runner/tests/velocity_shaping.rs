//! Velocity reaches every note through one chain on every path: the velocity the tile's
//! intensity gives, the X/Y Velocity lane replacing it scaled by that, the pad level or a MIDI
//! slot's own velocity, and the instrument's Vel Curve and Vel Scale last.

use super::*;
use platform_core::MusicalEvent;

mod midi_chain;
mod per_instrument;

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
    set_menu(&mut runner, "instruments.0.velocityScalePct", json!(50));
    assert_eq!(tapped_velocity(&mut runner, 2, 3), 48);
    set_menu(&mut runner, "instruments.0.velocityCurve", json!("hard"));
    assert_eq!(tapped_velocity(&mut runner, 2, 3), 36);
}

#[test]
fn an_x_velocity_lane_replaces_the_base_scaled_by_the_intensity_then_vel_scale() {
    let mut runner = synth_keys();
    let lane = runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::Velocity);
    (lane.enabled, lane.from, lane.to) = (true, 100, 100);
    assert_eq!(tapped_velocity(&mut runner, 2, 3), 100, "the lane");

    set_menu(&mut runner, "layers.0.link.intensity.offset", json!(-24));
    assert_eq!(
        tapped_velocity(&mut runner, 2, 3),
        75,
        "intensity 72 of the base 96 scales 100"
    );

    set_menu(&mut runner, "instruments.0.velocityScalePct", json!(50));
    assert_eq!(tapped_velocity(&mut runner, 2, 3), 38, "Vel Scale last");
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
    set_menu(&mut runner, "instruments.0.velocityScalePct", json!(50));
    assert_eq!(velocity(&send(&mut runner, [0x90, 60, 80])), Some(40));
}
