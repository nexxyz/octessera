use super::*;
use crate::native_menu::PlatformAction;

#[test]
pub(crate) fn play_fx_grid_press_and_release_emit_audio_commands() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Fx);
    runner.play_fx_assignments.push(NativePlayFxAssignment {
        x: 2,
        y: 3,
        config: literal_play_fx(json!({
            "fxType": "stutter",
            "targetKey": "master",
            "params": { "rateHz": 12, "depthPct": 70 }
        })),
    });

    let start = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert!(start.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if matches!(effects.as_slice(), [RuntimePlatformEffect::AudioCommand { command: RuntimeAudioCommand::MomentaryFxStart { id, fx_type, params, .. } }] if id == "momentary-fx:2:3" && fx_type == "stutter" && params.get("rateHz") == Some(&json!(12)))
    )));
    let start_index = start
        .iter()
        .position(|message| {
            matches!(
                message,
                RunnerMessage::PlatformEffects { effects }
                    if effects.iter().any(|effect| matches!(
                        effect,
                        RuntimePlatformEffect::AudioCommand {
                            command: RuntimeAudioCommand::MomentaryFxStart { .. }
                        }
                    ))
            )
        })
        .unwrap();
    assert!(start
        .iter()
        .take(start_index)
        .any(|message| matches!(message, RunnerMessage::AudioCommands { .. })));
    assert!(start
        .iter()
        .skip(start_index + 1)
        .all(|message| !matches!(message, RunnerMessage::AudioCommands { .. })));

    let stop = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    assert!(stop.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects == &vec![RuntimePlatformEffect::AudioCommand { command: RuntimeAudioCommand::MomentaryFxStop { id: "momentary-fx:2:3".into(), epoch: 1 } }]
    )));
}

#[test]
pub(crate) fn play_fx_same_config_assignment_toggles_tile_clear() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let config = literal_play_fx(
        json!({ "fxType": "stutter", "targetKey": "master", "params": { "rateHz": 8 } }),
    );
    runner.play_fx_selected = config;
    runner.handle_play_fx_assignment_grid_press(1, 2);
    assert_eq!(runner.play_fx_assignments.len(), 1);

    runner.handle_play_fx_assignment_grid_press(1, 2);
    assert!(runner.play_fx_assignments.is_empty());
}

#[test]
fn play_fx_assign_stays_open_stamps_the_fx_shown_and_ends_with_back() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let fx = |fx_type: &str| {
        literal_play_fx(json!({ "fxType": fx_type, "targetKey": "master", "params": {} }))
    };
    let assigned = |runner: &NativeRunner, fx_type: &str| {
        let assignments = runner.play_fx_assignments.iter();
        assignments
            .filter(|assigned| assigned.config.fx_type == fx_type)
            .count()
    };
    runner.play_fx_selected = fx("stutter");
    super::in_place_menu_actions::press_key(&mut runner, "play.fx.map");
    grid_tap(&mut runner, 0, 0);
    grid_tap(&mut runner, 1, 0);
    assert_eq!(assigned(&runner, "stutter"), 2);
    assert!(runner.active_play_fx.is_empty(), "assigning plays nothing");

    runner.play_fx_selected = fx("freeze");
    held(&mut runner, "button_shift", |runner| {
        grid_tap(runner, 3, 0);
        assert_eq!(assigned(runner, "freeze"), 8);
        grid_tap(runner, 3, 0);
        assert_eq!(assigned(runner, "freeze"), 0, "the same line again clears");
        held(runner, "button_fn", |runner| grid_tap(runner, 3, 0));
    });
    assert_eq!(assigned(&runner, "freeze"), 8);

    runner.play_fx_selected = fx("none");
    grid_tap(&mut runner, 3, 1);
    assert_eq!(assigned(&runner, "freeze"), 7);
    assert_eq!(assigned(&runner, "none"), 0);

    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    assert_eq!(runner.grid_assign, None);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
    assert_eq!(runner.active_play_fx.len(), 1);
}

#[test]
pub(crate) fn play_fx_press_takes_over_its_type_and_limits_concurrency() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Fx);
    for (x, fx_type) in ["stutter", "freeze", "filter_sweep", "pitch_shift"]
        .iter()
        .enumerate()
    {
        runner.play_fx_assignments.push(NativePlayFxAssignment {
            x,
            y: 0,
            config: literal_play_fx(
                json!({ "fxType": fx_type, "targetKey": "master", "params": {} }),
            ),
        });
    }
    runner.play_fx_assignments.push(NativePlayFxAssignment {
        x: 4,
        y: 0,
        config: literal_play_fx(json!({ "fxType": "freeze", "targetKey": "master", "params": {} })),
    });
    runner.play_fx_assignments.push(NativePlayFxAssignment {
        x: 5,
        y: 0,
        config: literal_play_fx(json!({ "fxType": "glitch", "targetKey": "master", "params": {} })),
    });

    for x in 0..2 {
        assert!(!runner.play_fx_press_effects(x, 0).is_empty());
    }
    assert_eq!(runner.active_play_fx.len(), 2);

    assert_eq!(runner.play_fx_press_effects(4, 0).len(), 2);
    assert_eq!(runner.active_play_fx.len(), 2);

    let limited = runner.play_fx_press_effects(5, 0);
    assert!(limited.is_empty());
    assert_eq!(runner.active_play_fx.len(), 2);
}

#[test]
pub(crate) fn play_fx_overlay_marks_active_and_limited_tiles() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Fx);
    runner.play_fx_assignments.push(NativePlayFxAssignment {
        x: 0,
        y: 0,
        config: literal_play_fx(
            json!({ "fxType": "stutter", "targetKey": "master", "params": {} }),
        ),
    });
    runner.play_fx_assignments.push(NativePlayFxAssignment {
        x: 1,
        y: 0,
        config: literal_play_fx(
            json!({ "fxType": "stutter", "targetKey": "master", "params": {} }),
        ),
    });
    runner.active_play_fx = ["0:0", "2:0"]
        .into_iter()
        .zip(["stutter", "freeze"])
        .map(|(tile, fx_type)| NativeActivePlayFx {
            tile_id: format!("momentary-fx:{tile}"),
            fx_type: fx_type.into(),
            voice_id: format!("momentary-fx:{tile}"),
            edits: Default::default(),
        })
        .collect();

    let snapshot = runner.snapshot().unwrap();
    let tiles = led_tiles(&snapshot);
    let active = &tiles[display_index(0, 0)];
    let limited = &tiles[display_index(1, 0)];

    let active_brightness = active["r"].as_i64().unwrap()
        + active["g"].as_i64().unwrap()
        + active["b"].as_i64().unwrap();
    let limited_brightness = limited["r"].as_i64().unwrap()
        + limited["g"].as_i64().unwrap()
        + limited["b"].as_i64().unwrap();
    assert!(active_brightness > limited_brightness);
}

#[test]
pub(crate) fn play_fx_overlay_uses_canonical_fx_palette() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Fx);
    for (x, fx_type) in ["stutter", "freeze", "filter_sweep", "pitch_shift"]
        .into_iter()
        .enumerate()
    {
        runner.play_fx_assignments.push(NativePlayFxAssignment {
            x,
            y: 0,
            config: literal_play_fx(
                json!({ "fxType": fx_type, "targetKey": "master", "params": {} }),
            ),
        });
    }

    let snapshot = runner.snapshot().unwrap();
    let tiles = led_tiles(&snapshot);

    assert_eq!(
        tiles[display_index(0, 0)],
        led_rgb(platform_core::palette::YELLOW)
    );
    assert_eq!(
        tiles[display_index(1, 0)],
        led_rgb(platform_core::palette::BLUE)
    );
    assert_eq!(
        tiles[display_index(2, 0)],
        led_rgb(platform_core::palette::GREEN)
    );
    assert_eq!(
        tiles[display_index(3, 0)],
        led_rgb(platform_core::palette::MAGENTA)
    );
}

#[test]
pub(crate) fn play_fx_map_to_grid_stores_config_and_payload_round_trips() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.play_fx_selected = literal_play_fx(json!({
        "fxType": "pitch_shift",
        "targetKey": "fx_bus_1",
        "params": { "semitones": 7, "cents": 12, "slideInMs": 120, "slideOutMs": 180, "mixPct": 65 }
    }));
    let _ = runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::PlatformEffect(
            PlatformAction::PlayFxMap,
        ))
        .unwrap();
    assert!(runner.grid_assign == Some(GridAssign::PlayFx));
    device_input(&mut runner, json!({ "type": "grid_press", "x": 4, "y": 5 }));
    assert_eq!(runner.play_fx_assignments.len(), 1);
    assert_eq!(runner.play_fx_assignments[0].config.fx_type, "pitch_shift");

    let payload = runner.config_payload();
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_config_payload(payload).unwrap();
    assert_eq!(loaded.play_fx_assignments.len(), 1);
    assert_eq!(loaded.play_fx_assignments[0].x, 4);
    assert_eq!(loaded.play_fx_assignments[0].config.params["semitones"], 7);
    assert_eq!(
        loaded.play_fx_assignments[0].config.params["slideInMs"],
        120
    );
    assert_eq!(
        loaded.play_fx_assignments[0].config.params["slideOutMs"],
        180
    );
}

#[test]
pub(crate) fn a_slow_clock_drift_retimes_the_clock_a_held_dub_throw_follows_once_it_adds_up() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.sync_source = SyncSource::External;
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Fx);
    runner.play_fx_assignments.push(NativePlayFxAssignment {
        x: 0,
        y: 0,
        config: literal_play_fx(
            json!({ "fxType": "dub_throw", "targetKey": "master", "params": { "delayNote": 3 } }),
        ),
    });
    let mut at = std::time::Instant::now();
    runner.observe_external_clock_tempo_at(at);
    let mut clocks = |runner: &mut NativeRunner, bpm: f64, pulses: u32| {
        let pulse = std::time::Duration::from_secs_f64(60.0 / bpm / 24.0);
        for _ in 0..pulses {
            at += pulse;
            runner.observe_external_clock_tempo_at(at);
        }
        usize::from(runner.pending.tempo_anchor.take().is_some())
    };
    // The first beat after the clock starts sets the tempo; whole bars measure it after that.
    assert_eq!(
        clocks(&mut runner, 120.0, 24 + 96),
        1,
        "the first measured tempo"
    );
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));

    assert_eq!(clocks(&mut runner, 120.7, 96), 0, "0.6 % is jitter");
    assert_eq!(
        clocks(&mut runner, 121.4, 96),
        1,
        "1.2 % off the timed tempo"
    );
    assert_eq!(
        clocks(&mut runner, 122.1, 96),
        0,
        "0.6 % off the retimed tempo"
    );
}

#[test]
fn an_external_clock_is_measured_on_the_runners_clock() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::External;
    let mut at = std::time::Instant::now();
    for _ in 0..=96 {
        runner.test_set_display_time(at);
        runner
            .send(HostMessage::MidiRealtimeClock {
                pulses: 1,
                arrival: None,
            })
            .unwrap();
        at += std::time::Duration::from_secs_f64(60.0 / 100.0 / 24.0);
    }
    assert_eq!(runner.clock_bpm().round(), 100.0);
}

#[test]
pub(crate) fn play_fx_targets_on_fx_bus_3_and_4_round_trip() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["playFx"] = json!({
        "selected": { "fxType": "stutter", "targetKey": "fx_bus_4", "stutter": {} },
        "assignments": [
            { "x": 1, "y": 2, "config": { "fxType": "crush", "targetKey": "fx_bus_3", "params": {} } }
        ]
    });
    runner.apply_config_payload(payload).unwrap();

    let saved = runner.config_payload();
    let mut fresh = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    fresh.apply_config_payload(saved).unwrap();
    assert_eq!(fresh.play_fx_selected.target_key, "fx_bus_4");
    assert_eq!(fresh.play_fx_assignments[0].config.target_key, "fx_bus_3");
}

#[test]
fn play_fx_setups_save_the_shape_they_load_from() {
    let wire = json!({
        "fxType": "dub_throw",
        "targetKey": "instrument_2",
        "params": {
            "delayMode": 1,
            "delayMs": 500,
            "delayNote": 7,
            "feedbackPct": 55,
            "mixPct": 40
        }
    });
    let config = super::super::play_fx::config::PlayFxConfig::from_dto(
        &serde_json::from_value(wire.clone()).unwrap(),
    );
    assert_eq!(config.fx_type, "dub_throw");
    assert_eq!(config.target_key, "instrument_2");
    assert_eq!(config.params["feedbackPct"], 55);
    assert_eq!(serde_json::to_value(&config).unwrap(), wire);

    for default in [crate::desktop_default_config(), crate::pi_default_config()] {
        let play_fx = &default["runtimeConfig"]["playFx"];
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.apply_config_payload(default.clone()).unwrap();
        let saved = runner.config_payload();
        assert_eq!(&saved["runtimeConfig"]["playFx"], play_fx);
    }
}
