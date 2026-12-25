use super::*;
use crate::native_menu::PlatformAction;

fn input(runner: &mut NativeRunner, input: Value) -> Vec<RunnerMessage> {
    device_input(runner, input)
}

fn drum_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["instruments"][0]["type"] = json!("drum");
    runner.apply_config_payload(payload).unwrap();
    runner
}

fn tile(runner: &NativeRunner, x: usize, y: usize) -> Option<Value> {
    runner.instruments[0].drum_config["assignments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tile| tile["x"] == x && tile["y"] == y)
        .cloned()
}

fn press(runner: &mut NativeRunner, x: usize, y: usize) {
    input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
}

fn with_modifier(runner: &mut NativeRunner, modifier: &str, x: usize, y: usize) {
    input(runner, json!({ "type": modifier, "pressed": true }));
    press(runner, x, y);
    input(runner, json!({ "type": modifier, "pressed": false }));
}

fn assign_voice(runner: &mut NativeRunner, voice: usize) {
    runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::PlatformEffect(
            PlatformAction::DrumAssign { slot: 0, voice },
        ))
        .unwrap();
}

fn set_stamp(runner: &mut NativeRunner, tune: i32, fine: i32, level: &str) {
    for (key, value) in [("tuneSemis", tune), ("tuneCents", fine)] {
        let key = format!("instruments.0.tile.{key}");
        runner.menu.set_number_value_for_key(&key, value);
        runner.apply_or_schedule_menu_key(&key).unwrap();
    }
    runner
        .menu
        .set_enum_value_for_key("instruments.0.tile.level", level);
    runner
        .apply_or_schedule_menu_key("instruments.0.tile.level")
        .unwrap();
}

#[test]
fn drum_rows_and_columns_stamp_every_tile_and_a_fully_stamped_line_clears() {
    let mut runner = drum_runner();
    assign_voice(&mut runner, 1);
    press(&mut runner, 3, 0);
    assert_eq!(tile(&runner, 3, 0).unwrap()["voice"], 1);

    assert_eq!(
        runner.snapshot().unwrap()["display"]["toast"],
        "V2 +0 +0c Base"
    );

    with_modifier(&mut runner, "button_shift", 3, 0);
    for x in 0..GRID_WIDTH {
        assert_eq!(tile(&runner, x, 0).unwrap()["voice"], 1);
    }
    assert_eq!(
        runner.snapshot().unwrap()["display"]["toast"],
        "row +0 +0c Base"
    );
    with_modifier(&mut runner, "button_shift", 5, 0);
    for x in 0..GRID_WIDTH {
        assert!(tile(&runner, x, 0).is_none());
    }
    assert_eq!(
        runner.snapshot().unwrap()["display"]["toast"],
        "Cleared row"
    );

    assign_voice(&mut runner, 2);
    press(&mut runner, 4, 3);
    with_modifier(&mut runner, "button_combined_modifier", 4, 1);
    for y in 0..GRID_HEIGHT {
        assert_eq!(tile(&runner, 4, y).unwrap()["voice"], 2);
    }
    assert!(tile(&runner, 3, 3).is_none());
    assert_eq!(
        runner.snapshot().unwrap()["display"]["toast"],
        "col +0 +0c Base"
    );
    with_modifier(&mut runner, "button_combined_modifier", 4, 6);
    assert_eq!(
        runner.snapshot().unwrap()["display"]["toast"],
        "Cleared col"
    );
}

#[test]
fn a_press_outside_the_grid_stamps_nothing_shows_no_toast_and_leaves_the_config_clean() {
    let mut runner = drum_runner();
    assign_voice(&mut runner, 0);
    runner.display.toast = None;
    runner.config_dirty = false;
    let before = runner.instruments[0].drum_config["assignments"].clone();
    for (shift, combined) in [(false, false), (true, false), (false, true)] {
        runner.display.ui.shift_held = shift;
        runner.display.ui.combined_modifier_held = combined;
        runner.handle_grid_assign_press(GRID_WIDTH, GRID_HEIGHT);
    }
    assert_eq!(runner.instruments[0].drum_config["assignments"], before);
    assert!(runner.display.toast.is_none());
    assert!(!runner.config_dirty);

    runner.instruments[1].kind = InstrumentType::Sampler;
    runner.grid_assign = Some(GridAssign::Sample { slot: 1 });
    runner.display.ui.shift_held = true;
    runner.handle_grid_assign_press(0, GRID_HEIGHT);
    assert!(runner.instruments[1].sample_assignments.is_empty());
    assert!(runner.display.toast.is_none());
    assert!(!runner.config_dirty);
}

#[test]
fn drum_tiles_stamp_tune_fine_and_level_and_restamping_replaces_or_clears() {
    let mut runner = drum_runner();
    set_stamp(&mut runner, 7, -25, "High");
    assign_voice(&mut runner, 0);
    press(&mut runner, 1, 0);
    assert_eq!(
        tile(&runner, 1, 0).unwrap(),
        json!({ "x": 1, "y": 0, "voice": 0, "tuneSemis": 7, "tuneCents": -25, "level": "high" })
    );
    assert_eq!(
        runner.snapshot().unwrap()["display"]["toast"],
        "V1 +7 -25c High"
    );

    set_stamp(&mut runner, -3, 0, "Base");
    press(&mut runner, 1, 0);
    assert_eq!(
        tile(&runner, 1, 0).unwrap(),
        json!({ "x": 1, "y": 0, "voice": 0, "tuneSemis": -3 })
    );
    press(&mut runner, 1, 0);
    assert!(tile(&runner, 1, 0).is_none());
    assert_eq!(runner.snapshot().unwrap()["display"]["toast"], "Cleared");
    let payload = runner.config_payload();
    assert_eq!(
        payload["runtimeConfig"]["instruments"][0]["tileStamp"],
        json!({ "tuneSemis": -3, "tuneCents": 0, "level": null })
    );
    let mut reloaded = drum_runner();
    reloaded.apply_config_payload(payload).unwrap();
    assert_eq!(
        reloaded.instruments[0].tile_stamp,
        NativeTileStamp {
            tune_semis: -3,
            tune_cents: 0,
            level: None,
        }
    );
    assert_eq!(
        reloaded.menu.number_for_key("instruments.0.tile.tuneSemis"),
        Some(-3)
    );
}

#[test]
fn stamped_drum_level_scales_velocity_and_follow_pitch_and_transpose_are_opt_in() {
    let mut runner = drum_runner();
    Arc::make_mut(&mut runner.instruments[0].drum_config)["assignments"] = json!([
        { "x": 2, "y": 0, "voice": 2, "tuneSemis": 3, "tuneCents": 10, "level": "low" }
    ]);
    let route = |runner: &NativeRunner, transpose: i8, note: u8| {
        super::super::modulation::tile_routing::route_tile_events(
            vec![MusicalEvent::NoteOn {
                channel: 0,
                note,
                velocity: 127,
                duration_ms: Some(100),
            }],
            &[platform_core::TileTriggerIntent {
                x: 2,
                y: 0,
                degree: 0,
                kind: platform_core::TileTriggerKind::Activate,
                intensity: platform_core::DEFAULT_TILE_INTENSITY,
            }],
            0,
            &runner.instruments,
            None,
            transpose,
        )
        .sounded(&runner.instruments)
        .tile_hits()
    };
    let hit = route(&runner, 5, 64)[0].clone();
    assert_eq!((hit.pitch_cents, hit.velocity), (310, 45));
    Arc::make_mut(&mut runner.instruments[0].drum_config)["followPitch"] = json!(true);
    assert_eq!(route(&runner, 5, 64)[0].pitch_cents, 710);
    Arc::make_mut(&mut runner.instruments[0].drum_config)["followTranspose"] = json!(true);
    assert_eq!(route(&runner, 5, 64)[0].pitch_cents, 1210);
}

/// A kit plays its Base tiles at Base Vel and, with Vel Levels off, every tile at Base Vel, as a
/// Sampler does; the factory Base Vel 127 with Vel Levels on plays as kits did before both rows.
#[test]
fn drum_base_vel_and_the_vel_levels_switch_follow_the_sampler_rule() {
    let mut runner = drum_runner();
    Arc::make_mut(&mut runner.instruments[0].drum_config)["assignments"] = json!([
        { "x": 2, "y": 0, "voice": 2, "level": "low" },
        { "x": 3, "y": 0, "voice": 1 }
    ]);
    let velocities = |runner: &NativeRunner| {
        [2, 3].map(|x| {
            super::super::modulation::tile_routing::route_tile_events(
                vec![MusicalEvent::NoteOn {
                    channel: 0,
                    note: 60,
                    velocity: 100,
                    duration_ms: Some(100),
                }],
                &[platform_core::TileTriggerIntent {
                    x,
                    y: 0,
                    degree: 0,
                    kind: platform_core::TileTriggerKind::Activate,
                    intensity: platform_core::DEFAULT_TILE_INTENSITY,
                }],
                0,
                &runner.instruments,
                None,
                0,
            )
            .sounded(&runner.instruments)
            .tile_hits()[0]
                .velocity
        })
    };
    assert_eq!(velocities(&runner), [35, 75]);
    Arc::make_mut(&mut runner.instruments[0].drum_config)["baseVelocity"] = json!(64);
    assert_eq!(velocities(&runner), [35, 50]);
    Arc::make_mut(&mut runner.instruments[0].drum_config)["velocityLevelsEnabled"] = json!(false);
    assert_eq!(velocities(&runner), [50, 50]);
}

/// With Vel Levels off, the Level rows hide its group and Tile Level, and Assign stamps no level.
#[test]
fn a_drum_with_vel_levels_off_hides_its_level_rows_and_stamps_no_level() {
    let mut runner = drum_runner();
    set_stamp(&mut runner, 0, 0, "high");
    assert!(runner
        .menu
        .set_bool_value_for_key("instruments.0.drum.velocityLevelsEnabled", false));
    runner
        .apply_or_schedule_menu_key("instruments.0.drum.velocityLevelsEnabled")
        .unwrap();
    assert_eq!(
        runner.instruments[0].drum_config["velocityLevelsEnabled"],
        json!(false)
    );
    assert!(!runner.menu.focus_item_key("instruments.0.tile.level"));
    assert!(!runner
        .menu
        .focus_item_key("instruments.0.drum.velocityLevels.high"));
    assert!(runner
        .menu
        .focus_item_key("instruments.0.drum.baseVelocity"));
    assign_voice(&mut runner, 1);
    press(&mut runner, 2, 0);
    assert_eq!(tile(&runner, 2, 0).unwrap().get("level"), None);
}

#[test]
fn follow_transpose_lets_a_layer_that_only_feeds_drums_or_samples_transpose() {
    let mut runner = drum_runner();
    for slot in 0..4 {
        runner.instruments[slot].kind = InstrumentType::Drum;
    }
    runner.transpose.enabled[0] = true;
    runner.transpose.offsets[0] = 5;
    assert_eq!(runner.play_transpose_offset_for_layer(0), 0);

    Arc::make_mut(&mut runner.instruments[0].drum_config)["followTranspose"] = json!(true);
    assert_eq!(runner.play_transpose_offset_for_layer(0), 5);

    Arc::make_mut(&mut runner.instruments[0].drum_config)["followTranspose"] = json!(false);
    runner.instruments[0].kind = InstrumentType::Sampler;
    assert_eq!(runner.play_transpose_offset_for_layer(0), 0);
    runner.instruments[0].sample_follow_transpose = true;
    assert_eq!(runner.play_transpose_offset_for_layer(0), 5);
}

#[test]
fn drum_assignment_leds_use_world_to_display_index_and_override_play_fn_navigation() {
    let mut runner = drum_runner();
    assign_voice(&mut runner, 1);
    press(&mut runner, 2, 0);
    assign_voice(&mut runner, 2);
    press(&mut runner, 2, 7);
    runner.grid_assign = None;
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::PlatformEffect(
            PlatformAction::DrumAssign { slot: 0, voice: 1 },
        ))
        .unwrap();
    input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let leds = led_tiles(&runner.snapshot().unwrap());
    assert_eq!(
        leds[display_index(2, 0)],
        led_rgb(platform_core::palette::WHITE)
    );
    assert_eq!(
        leds[display_index(2, 7)],
        led_rgb(dim_rgb(platform_core::palette::WHITE, 3))
    );
    assert_eq!(leds[display_index(7, 6)], led_rgb([0, 0, 0]));
    input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
}
