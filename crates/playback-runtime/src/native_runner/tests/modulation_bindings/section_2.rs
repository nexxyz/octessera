use super::*;

#[test]
pub(crate) fn play_xy_binding_updates_native_runtime_config() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.smoothing_ms = 0;
    runner.xy.invert_x = true;
    runner.xy.x_binding = Some(NativeParamBinding {
        key: "instruments.0.velocityScalePct".into(),
        label: Some("Vel Scale".into()),
        kind: "number".into(),
        min: Some(0.0),
        max: Some(200.0),
        step: Some(1.0),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: true,
    });

    let _messages = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 4 }));

    assert_eq!(runner.instruments[0].velocity_shape.scale_pct, 200);
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["xy"]["x"]["key"],
        "instruments.0.velocityScalePct"
    );
}

#[test]
pub(crate) fn xy_mapping_execute_action_keeps_menu_on_xy_axis_picker() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.play_mode = PlayMode::Xy;
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("xy:x"));

    runner
        .execute_menu_action(NativeMenuAction::SetParamBinding {
            target: "xy:x".into(),
            binding: NativeParamBindingSpec {
                key: "instruments.0.synth.filter.cutoffHz".into(),
                label: Some("Cutoff".into()),
                kind: "number".into(),
                min: Some(0),
                max: Some(255),
                step: Some(1),
                user_min: None,
                user_max: None,
                options: vec![],
                invert: false,
            },
        })
        .unwrap();

    assert_eq!(
        runner.xy.x_binding.as_ref().unwrap().key,
        "instruments.0.synth.filter.cutoffHz"
    );
    assert_eq!(
        runner.menu.current_focus_path(),
        "Menu > Play > XY > X Axis: I1 Cutoff"
    );
    let snapshot = runner.snapshot().unwrap();
    assert_eq!(snapshot["display"]["title"], "/P/XY");
}

#[test]
pub(crate) fn xy_binding_can_drive_link_fx_bus_and_global_fx_params() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.smoothing_ms = 0;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "feedback": 0.35, "timeMs": 250, "mixPct": 35 });
    runner.global_fx_slots[0] = "vinyl".into();
    runner.global_fx_params[0] =
        json!({ "cracklePct": 8, "saturationPct": 15, "warpDepthPct": 5, "mixPct": 100 });
    runner.xy.x_binding = Some(number_binding(
        "layers.0.link.pitch.xSteps",
        "Steps",
        -16.0,
        16.0,
        1.0,
    ));
    runner.xy.y_binding = Some(number_binding(
        "mixer.buses.0.slot1.delay.feedback",
        "Feedback",
        0.0,
        98.0,
        1.0,
    ));

    let _messages = device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));

    assert_eq!(runner.layers[0].link.x.pitch_steps, 16);
    assert_eq!(runner.fx_buses[0].slots[0].params["feedback"], json!(0.98));

    runner.set_param_binding_target(
        "xy:x",
        Some(number_binding(
            "mixer.master.slots.0.vinyl.cracklePct",
            "Crackle",
            0.0,
            100.0,
            1.0,
        )),
    );
    runner.set_param_binding_target(
        "xy:y",
        Some(number_binding(
            "play.fx.stutter.rateHz",
            "Rate",
            1.0,
            32.0,
            1.0,
        )),
    );
    runner.play_fx_selected = literal_play_fx(
        json!({ "fxType": "stutter", "targetKey": "master", "params": { "rateHz": 8, "depthPct": 100 } }),
    );

    runner.refresh_xy_runtime_sources();
    runner.process_modulation_step(false).unwrap();

    assert_eq!(runner.global_fx_params[0]["cracklePct"], json!(100));
    assert_eq!(runner.play_fx_selected.params["rateHz"], 32);
    validate_config_payload(&runner.config_payload()).unwrap();
}

#[test]
pub(crate) fn xy_fx_param_bindings_emit_live_audio_commands_and_scale_mid_q() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.smoothing_ms = 0;
    runner.fx_buses[0].slots[2].fx_type = "eq".into();
    runner.fx_buses[0].slots[2].params = json!({ "midQ": 1.0, "mixPct": 100 });
    runner.global_fx_slots[0] = "eq".into();
    runner.global_fx_params[0] = json!({ "midQ": 1.0, "mixPct": 100 });
    runner.xy.x_binding = Some(number_binding(
        "mixer.buses.0.slot3.eq.midQ",
        "Mid Q",
        25.0,
        2000.0,
        25.0,
    ));
    runner.xy.y_binding = Some(number_binding(
        "mixer.master.slots.0.eq.midQ",
        "Mid Q",
        25.0,
        2000.0,
        25.0,
    ));

    let messages = device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    let commands = messages
        .into_iter()
        .find_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands),
            _ => None,
        })
        .unwrap_or_default();

    assert_eq!(runner.fx_buses[0].slots[2].params["midQ"], json!(20.0));
    assert_eq!(runner.global_fx_params[0]["midQ"], json!(20.0));
    assert!(
        commands.iter().any(|command| matches!(
            command,
            RuntimeAudioCommand::SetFxBusParam {
                bus_index: 0,
                slot_index: 2,
                param: realtime_engine::synth::FxParamId::MidQ,
                value,
                ..
            } if (*value - 20.0).abs() < f32::EPSILON
        )),
        "{commands:?}"
    );
    assert!(commands.iter().any(|command| matches!(
        command,
        RuntimeAudioCommand::SetGlobalFxParam {
            slot_index: 0,
            param: realtime_engine::synth::FxParamId::MidQ,
            value,
            ..
        } if (*value - 20.0).abs() < f32::EPSILON
    )));
}

#[test]
pub(crate) fn invalid_aux_and_xy_bindings_are_rejected_on_load() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for (key, binding) in [
        (
            "auxBindings",
            json!({ "aux1": { "turnKey": "../../bad", "pressAction": null } }),
        ),
        (
            "xy",
            json!({ "x": { "key": "unknown.path", "kind": "number" } }),
        ),
    ] {
        let payload = config_with(&runner, json!({ "runtimeConfig": { key: binding } }));
        assert_rejected_without_byte_changes(&mut runner, payload);
    }
}

#[test]
pub(crate) fn numeric_binding_user_range_maps_values_and_round_trips() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.smoothing_ms = 0;
    runner.xy.x_binding = Some(NativeParamBinding {
        key: "instruments.0.mixer.volume".into(),
        label: Some("Volume".into()),
        kind: "number".into(),
        min: Some(0.0),
        max: Some(100.0),
        step: Some(1.0),
        user_min: Some(20.0),
        user_max: Some(80.0),
        options: vec![],
        invert: false,
    });

    device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 0 }));

    assert_eq!(runner.instruments[0].volume, 46);
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["xy"]["x"]["userMin"],
        20.0
    );
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["xy"]["x"]["userMax"],
        80.0
    );
}

#[test]
pub(crate) fn custom_range_invert_equal_and_partial_ranges_are_sanitized() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.smoothing_ms = 0;
    runner.xy.invert_x = true;
    runner
        .apply_config_payload(config_with(
            &runner,
            json!({
                "runtimeConfig": {
                    "xy": {
                            "x": {
                                "key": "instruments.0.mixer.volume",
                                "label": "Volume",
                                "kind": "number",
                                "min": 0,
                                "max": 100,
                                "step": 1,
                                "userMin": 90,
                                "userMax": 10,
                                "invert": true
                            }
                        }
                    }
            }),
        ))
        .unwrap();

    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.smoothing_ms = 0;
    let binding = runner.xy.x_binding.as_ref().unwrap();
    assert_eq!(binding.user_min, Some(10.0));
    assert_eq!(binding.user_max, Some(90.0));
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 0 }));
    assert_eq!(runner.instruments[0].volume, 67);

    runner.set_param_binding_range_value("xy:x", true, 42);
    runner.set_param_binding_range_value("xy:x", false, 42);
    assert_eq!(runner.instruments[0].volume, 42);

    runner.xy.invert_x = false;
    runner.xy.x_binding.as_mut().unwrap().user_min = None;
    runner.xy.x_binding.as_mut().unwrap().user_max = Some(60.0);
    runner.refresh_xy_runtime_sources();
    runner.process_modulation_step(false).unwrap();
    assert_eq!(runner.instruments[0].volume, 43);
}

#[test]
pub(crate) fn a_user_range_outside_the_target_range_is_dropped_and_a_partial_one_clamped() {
    let ranged = |user_min: Option<f64>, user_max: Option<f64>| {
        let mut binding = number_binding("mixer.buses.0.pan", "Pan", 0.0, 32.0, 1.0);
        binding.user_min = user_min;
        binding.user_max = user_max;
        sanitize_binding_user_range(&mut binding);
        (binding.user_min, binding.user_max)
    };
    assert_eq!(ranged(Some(109.0), Some(207.0)), (None, None));
    assert_eq!(ranged(Some(207.0), Some(109.0)), (None, None));
    assert_eq!(ranged(Some(40.0), None), (None, None));
    assert_eq!(ranged(None, Some(-5.0)), (None, None));
    assert_eq!(ranged(Some(10.0), Some(60.0)), (Some(10.0), Some(32.0)));
    assert_eq!(ranged(Some(10.0), Some(20.0)), (Some(10.0), Some(20.0)));
}

#[test]
pub(crate) fn enum_and_bool_bindings_drop_user_ranges_on_load() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(config_with(
            &runner,
            json!({
                "runtimeConfig": {
                    "xy": {
                            "x": {
                                "key": "layers.0.link.triggerProbabilityMode",
                                "label": "Mode",
                                "kind": "enum",
                                "options": ["zero", "custom", "full"],
                                "userMin": 10,
                                "userMax": 20,
                                "invert": false
                            }
                        }
                    }
            }),
        ))
        .unwrap();

    let binding = runner.xy.x_binding.as_ref().unwrap();
    assert_eq!(binding.kind, "enum");
    assert_eq!(binding.user_min, None);
    assert_eq!(binding.user_max, None);
}

#[test]
pub(crate) fn range_rows_edit_xy_and_param_mod_bindings_only() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.play_mode = PlayMode::Xy;
    runner.xy.x_binding = Some(number_binding(
        "instruments.0.mixer.volume",
        "Volume",
        0.0,
        100.0,
        1.0,
    ));
    runner.layers[0].param_mods.x[0] = Some(number_binding(
        "instruments.0.mixer.pan",
        "Pan",
        0.0,
        32.0,
        1.0,
    ));
    runner.rebuild_menu();

    assert!(runner.menu.focus_item_key("xy:x.rangeMin"));
    runner.menu.state.editing = true;
    runner.menu.turn(25);
    runner.apply_current_menu_edit().unwrap();
    assert_eq!(runner.xy.x_binding.as_ref().unwrap().user_min, Some(25.0));
    assert_eq!(
        runner.layers[0].param_mods.x[0].as_ref().unwrap().user_min,
        None
    );

    assert!(runner.menu.focus_item_key("param:0:x:0.rangeMax"));
    runner.menu.state.editing = true;
    runner.menu.turn(-8);
    runner.apply_current_menu_edit().unwrap();
    assert_eq!(
        runner.layers[0].param_mods.x[0].as_ref().unwrap().user_max,
        Some(24.0)
    );
    assert_eq!(runner.xy.x_binding.as_ref().unwrap().user_max, None);
}

#[test]
pub(crate) fn aux_numeric_binding_picker_hides_range_rows() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .execute_menu_action(NativeMenuAction::SetParamBinding {
            target: "aux:0:turn".into(),
            binding: NativeParamBindingSpec {
                key: "instruments.0.mixer.volume".into(),
                label: Some("Volume".into()),
                kind: "number".into(),
                min: Some(0),
                max: Some(100),
                step: Some(1),
                user_min: None,
                user_max: None,
                options: vec![],
                invert: false,
            },
        })
        .unwrap();
    runner.rebuild_menu();

    assert!(!runner.menu.focus_item_key("aux:0:turn.rangeMin"));
    assert!(!runner.menu.focus_item_key("aux:0:turn.rangeMax"));
}

#[test]
pub(crate) fn instrument_filter_aux_and_xy_bindings_survive_config_load() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["auxBindings"]["aux1"] =
        json!({ "turnKey": "instruments.1.sample.filter.cutoffHz", "pressAction": null });
    payload["runtimeConfig"]["xy"]["x"] = json!({
        "key": "instruments.0.synth.filter.cutoffHz",
        "label": "Cutoff",
        "kind": "number",
        "min": 0,
        "max": 255,
        "step": 1,
        "invert": false
    });
    payload["runtimeConfig"]["xy"]["y"] = json!({
        "key": "instruments.0.synth.filter.resonance",
        "label": "Res",
        "kind": "number",
        "min": 0,
        "max": 255,
        "step": 1,
        "invert": false
    });

    runner.apply_config_payload(payload).unwrap();

    assert_eq!(
        runner.aux_bindings[0].as_ref().unwrap().turn_key.as_deref(),
        Some("instruments.1.sample.filter.cutoffHz")
    );
    assert_eq!(
        runner.xy.x_binding.as_ref().unwrap().key,
        "instruments.0.synth.filter.cutoffHz"
    );
    assert_eq!(
        runner.xy.y_binding.as_ref().unwrap().key,
        "instruments.0.synth.filter.resonance"
    );
}
