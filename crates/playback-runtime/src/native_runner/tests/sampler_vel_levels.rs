use super::*;

const LEVELS: &str = "instruments.0.sample.velocityLevelsEnabled";

fn turn_vel_levels(runner: &mut NativeRunner, on: bool) {
    runner.menu.set_bool_value_for_key(LEVELS, on);
    runner.apply_or_schedule_menu_key(LEVELS).unwrap();
    runner.rebuild_menu();
}

fn pressed_velocity(runner: &mut NativeRunner) -> u8 {
    let mut messages = device_input(runner, json!({ "type": "grid_press", "x": 1, "y": 3 }));
    messages.extend(device_input(
        runner,
        json!({ "type": "grid_release", "x": 1, "y": 3 }),
    ));
    messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::TileHits { hits } => hits.first().map(|hit| hit.velocity),
            _ => None,
        })
        .expect("the stamped tile plays")
}

/// A tile stamped High plays at Base Vel while Vel Levels is off, scaled by the trigger velocity
/// as a Base tile is, and at High again once Vel Levels is back on.
#[test]
fn vel_levels_off_plays_every_stamped_tile_at_base_vel_and_keeps_its_level() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].sample_base_velocity = 40;
    runner.instruments[0].sample_velocity_high = 127;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.rebuild_menu();
    runner.skip_startup_splash();
    turn_vel_levels(&mut runner, true);
    runner.instruments[0].tile_stamp.level = Some("high".into());
    runner.grid_assign = Some(GridAssign::Sample {
        slot: 0,
        sample_slot: 0,
    });
    runner.handle_grid_assign_press(1, 3);
    runner.grid_assign = None;
    let high = pressed_velocity(&mut runner);

    turn_vel_levels(&mut runner, false);
    let off = pressed_velocity(&mut runner);
    runner.instruments[0].sample_assignments[0].level = None;
    let base = pressed_velocity(&mut runner);
    runner.instruments[0].sample_assignments[0].level = Some("high".into());

    turn_vel_levels(&mut runner, true);
    assert!(high > base);
    assert_eq!(off, base);
    assert_eq!(pressed_velocity(&mut runner), high);
}
