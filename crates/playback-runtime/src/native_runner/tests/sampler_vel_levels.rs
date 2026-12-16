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

fn turn_sampler_row(runner: &mut NativeRunner, key: &str) -> Vec<RuntimeAudioCommand> {
    assert!(runner.menu.focus_item_key(key), "{key}");
    runner.menu.state.editing = true;
    audio_commands(&device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    ))
}

/// Base Vel, Vel Levels and the Loop rows reach the next hits without reloading the slot, which
/// would clear every voice it is playing.
#[test]
fn sampler_velocity_and_loop_rows_send_no_slot_reload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.instruments[0].sample_velocity_levels_enabled = true;
    runner.instruments[0].sample_playback[0].loop_mode = "forward";
    runner.instruments[0].sample_playback[0].loop_end_pct = 50;
    runner.rebuild_menu();
    runner.skip_startup_splash();
    let _ = runner.messages_with_snapshot().unwrap();
    for key in [
        "instruments.0.sample.baseVelocity",
        "instruments.0.sample.velocityLevels.high",
        "instruments.0.sample.slots.0.loopStartPct",
        "instruments.0.sample.slots.0.loopEndPct",
        "instruments.0.sample.slots.0.loopFadeMs",
    ] {
        let commands = turn_sampler_row(&mut runner, key);
        assert!(
            !commands
                .iter()
                .any(|command| matches!(command, RuntimeAudioCommand::SetInstrumentSlot { .. })),
            "{key}: {commands:?}"
        );
        if key.contains(".slots.") {
            let path = key.replace("instruments.0.", "");
            assert!(
                commands.iter().any(|command| matches!(
                    command,
                    RuntimeAudioCommand::SetSampleBankParam { path: sent, .. } if *sent == path
                )),
                "{key}: {commands:?}"
            );
        }
    }
}

/// A Sampler chosen on a fresh slot, or on any non-Sampler slot of the factory patch, starts as a
/// new Drum kit does, at Base Vel 96 with Vel Levels on; the factory Sampler keeps its own values.
#[test]
fn a_freshly_chosen_sampler_starts_at_the_drum_defaults_and_the_factory_sampler_keeps_its_own() {
    let fresh = NativeInstrumentSlot::new(0);
    assert_eq!(
        (
            fresh.sample_base_velocity,
            fresh.sample_velocity_levels_enabled
        ),
        (96, true)
    );
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    for (slot, instrument) in runner.instruments.iter().enumerate() {
        let expected = if instrument.kind == InstrumentType::Sampler {
            (100, false)
        } else {
            (96, true)
        };
        assert_eq!(
            (
                instrument.sample_base_velocity,
                instrument.sample_velocity_levels_enabled
            ),
            expected,
            "I{}",
            slot + 1
        );
    }
}
