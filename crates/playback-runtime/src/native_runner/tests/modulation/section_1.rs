use super::*;

#[test]
pub(crate) fn link_value_lanes_load_into_runner_and_menu_curve_edits_apply() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["layers"][0]["link"]["x"]["velocity"] = json!({
        "enabled": true,
        "from": 12,
        "to": 99,
        "gridOffset": 2,
        "curve": "curve"
    });
    payload["runtimeConfig"]["layers"][0]["link"]["y"]["filterResonance"] = json!({
        "enabled": true,
        "from": 3,
        "to": 77,
        "gridOffset": -1,
        "curve": "linear"
    });

    runner.apply_config_payload(payload).unwrap();

    assert!(
        runner.layers[0]
            .link
            .lane(ModulationAxis::X, LaneKind::Velocity)
            .enabled
    );
    assert_eq!(
        runner.layers[0]
            .link
            .lane(ModulationAxis::X, LaneKind::Velocity)
            .from,
        12
    );
    assert_eq!(
        runner.layers[0]
            .link
            .lane(ModulationAxis::X, LaneKind::Velocity)
            .to,
        99
    );
    assert_eq!(
        runner.layers[0]
            .link
            .lane(ModulationAxis::X, LaneKind::Velocity)
            .grid_offset,
        2
    );
    assert_eq!(
        runner.layers[0]
            .link
            .lane(ModulationAxis::X, LaneKind::Velocity)
            .curve,
        LaneCurve::Curve
    );
    assert!(
        runner.layers[0]
            .link
            .lane(ModulationAxis::Y, LaneKind::FilterResonance)
            .enabled
    );

    runner.rebuild_menu();
    runner
        .edit_menu_key("layers.0.link.x.velocity.curve", -1)
        .unwrap();
    assert_eq!(
        runner.layers[0]
            .link
            .lane(ModulationAxis::X, LaneKind::Velocity)
            .curve,
        LaneCurve::Linear
    );
}

#[test]
pub(crate) fn canonical_global_modulation_has_eight_slots_and_no_layer_ownership() {
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let runtime = runner.config_payload()["runtimeConfig"].clone();
    assert_eq!(runtime["linkLfos"].as_array().unwrap().len(), 8);
    assert!(runtime["xy"]["x"].is_null());
    assert!(runtime["xy"]["y"].is_null());
    for layer in runtime["layers"].as_array().unwrap() {
        assert!(layer.get("linkLfo").is_none());
        assert!(layer.get("xy").is_none());
    }
}

#[test]
pub(crate) fn canonical_duplicate_exclusive_claim_is_rejected() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    let binding = json!({
        "key": "layers.0.link.scanSections",
        "kind": "number",
        "min": 1,
        "max": 8,
        "step": 1
    });
    payload["runtimeConfig"]["layers"][0]["paramMods"]["x"][0] = binding.clone();
    payload["runtimeConfig"]["layers"][0]["paramMods"]["y"][0] = binding;

    assert!(runner.apply_config_payload(payload).is_err());
}

#[test]
pub(crate) fn global_lfo_menu_uses_keyed_slots_and_target_only_fast_paths() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.link_lfos[0].target = Some(number_binding(
        "instruments.0.mixer.volume",
        "Volume",
        0,
        100,
        1,
    ));
    runner.link_lfos[0].enabled = true;
    runner.rebuild_menu();
    for index in 0..8 {
        assert!(runner
            .menu
            .focus_item_key(&format!("linkLfos.{index}.depthPct")));
    }
    assert!(runner.menu.focus_item_key("linkLfos.0.depthPct"));
    runner.menu.state.editing = true;
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -25, "id": "main" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_eq!(runner.link_lfos[0].depth_pct, 75);
    assert!(runner.menu.focus_item_key("linkLfos.0.period"));
    runner.menu.state.editing = true;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -1, "id": "main" }),
    );
    assert_eq!(runner.link_lfos[0].period, "1/1T");
    assert!(runner.menu.focus_item_key("linkLfos.0.target.rangeMin"));
    runner.menu.state.editing = true;
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 7, "id": "main" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_eq!(
        runner.link_lfos[0].target.as_ref().unwrap().user_min,
        Some(7)
    );
}

#[test]
pub(crate) fn lfo_assignment_rejects_exclusive_and_lfo_config_targets() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for key in [
        "layers.0.link.triggerProbabilityHighPct",
        "linkLfos.1.depthPct",
    ] {
        runner.set_param_binding_target(
            "linkLfos.0.target",
            Some(NativeParamBinding {
                key: key.into(),
                label: None,
                kind: "number".into(),
                min: Some(0),
                max: Some(100),
                step: Some(1),
                user_min: None,
                user_max: None,
                options: vec![],
                invert: false,
            }),
        );
        assert!(runner.link_lfos[0].target.is_none());
    }
}

#[test]
pub(crate) fn global_lfo_phase_is_transient_without_audio_commands() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.link_lfos[0].phase_pulses = 17;
    let payload = runner.config_payload();
    assert!(payload["runtimeConfig"]["linkLfos"][0]
        .get("phasePulses")
        .is_none());
    runner.transport.transport = RuntimeTransportState::Playing;
    let messages = internal_pulses(&mut runner, 6);
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands } if commands.iter().any(|command| matches!(
            command,
            RuntimeAudioCommand::SetInstrumentMixer { .. }
                | RuntimeAudioCommand::SetFxBusMixer { .. }
                | RuntimeAudioCommand::SetFxBusSlot { .. }
                | RuntimeAudioCommand::SetGlobalFxSlot { .. }
        ))
    )));
}
