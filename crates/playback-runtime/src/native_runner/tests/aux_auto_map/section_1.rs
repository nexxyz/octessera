use super::*;

#[test]
pub(crate) fn aux_binding_payload_follows_platform_aux_encoder_count() {
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let payload = runner.config_payload();
    let bindings = payload["runtimeConfig"]["auxBindings"].as_object().unwrap();

    assert!(bindings.contains_key("aux1"));
    assert!(bindings.contains_key("aux2"));
    assert!(bindings.contains_key("aux3"));
    assert!(!bindings.contains_key("aux4"));
}

#[test]
pub(crate) fn aux_auto_map_config_load_disables_automatic_bindings() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["auxAutoMapEnabled"] = json!(false);

    runner.apply_config_payload(payload).unwrap();
    runner.menu.state.stack = synth_stack(&runner, "Filter");
    runner.menu.select_label("Cutoff");

    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );

    assert_eq!(
        runner.snapshot().unwrap()["settings"]["auxAutoMapEnabled"],
        false
    );
    assert_eq!(
        runner
            .menu
            .number_for_key("instruments.0.synth.filter.cutoffHz"),
        Some(221)
    );
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Trn-1: No binding"
    );
}

#[test]
pub(crate) fn auto_map_updates_synth_filter_and_prefixes_selected_row() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.state.stack = synth_stack(&runner, "Filter");
    runner.menu.select_label("Cutoff");

    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    let snapshot = snapshot_from(&messages);

    assert_eq!(
        runner
            .menu
            .number_for_key("instruments.0.synth.filter.cutoffHz"),
        Some(222)
    );
    assert!(snapshot["display"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line.as_str().unwrap_or("").starts_with("1-Cutoff")));
    assert!(snapshot["display"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line.as_str().unwrap_or("").contains("2-Res")));
    assert!(snapshot["display"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line.as_str().unwrap_or("").contains("3-Env")));
    assert!(snapshot["display"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line.as_str().unwrap_or("").contains("S1-Key")));
    assert!(snapshot["display"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line.as_str().unwrap_or("").contains("S2-Type")));
}

#[test]
pub(crate) fn auto_map_press_enters_sample_assign_and_prefixes_assign_action() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.rebuild_menu();
    runner
        .menu
        .open_labels(&["Shape", "I1: Sampler direct", "Sampler"]);
    runner.menu.select_label("Assign");

    let opened = runner.messages_with_snapshot().unwrap();
    assert!(snapshot_from(&opened)["display"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line.as_str().unwrap_or("") == "1!Assign"));

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );

    assert_eq!(
        runner.grid_assign,
        Some(GridAssign::Sample {
            slot: 0,
            sample_slot: 0
        })
    );
}

#[test]
pub(crate) fn auto_map_is_disabled_in_link_and_unbound_toast_uses_short_format() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.open_labels(&["Link"]);
    runner.menu.select_label("BPM");

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );

    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Trn-1: No binding"
    );
}

#[test]
pub(crate) fn disabled_auto_map_suppresses_display_prefixes() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.aux_auto_map_enabled = false;
    runner.rebuild_menu();
    runner.menu.state.stack = synth_stack(&runner, "Filter");
    runner.menu.select_label("Cutoff");

    let messages = runner.messages_with_snapshot().unwrap();
    assert!(snapshot_from(&messages)["display"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .all(|line| !line.as_str().unwrap_or_default().contains("1-Cutoff")));
}

#[test]
pub(crate) fn custom_aux_binding_still_works_when_auto_map_is_disabled() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.aux_auto_map_enabled = false;
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("masterVolume".into()),
        press_action: None,
    });

    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": -1 }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );

    assert_eq!(runner.display.ui.master_volume, 72);
}

#[test]
pub(crate) fn custom_aux_binding_overrides_auto_map_when_enabled() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.state.stack = synth_stack(&runner, "Filter");
    runner.menu.select_label("Type");
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("masterVolume".into()),
        press_action: None,
    });

    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": -1 }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );

    assert_eq!(runner.display.ui.master_volume, 72);
    assert_eq!(
        runner
            .menu
            .number_for_key("instruments.0.synth.filter.cutoffHz"),
        Some(221)
    );
}

#[test]
pub(crate) fn custom_binding_wins_on_the_build_behavior_row_under_manual_priority() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.open_labels(&["Build", "L1: life"]);
    runner.menu.select_label("Beh.: life");
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("masterVolume".into()),
        press_action: None,
    });

    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": -1 }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );

    assert_eq!(runner.display.ui.master_volume, 72);
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["layers"][0]["build"]["stepRate"],
        "1/8"
    );
}

#[test]
pub(crate) fn auto_map_build_life_turn_and_press_follow_behavior_context() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let life_items = &runner.menu.root.children[0].children[0].children;
    let interval_cursor = child_index_by_key(
        life_items,
        "layers.0.build.behaviorConfig.randomTickInterval",
    );
    runner.menu.open_labels(&["Build", "L1: life"]);
    runner.menu.state.cursor = interval_cursor;

    let before = runner
        .active_engine()
        .model()
        .unwrap()
        .tiles
        .iter()
        .filter(|tile| **tile)
        .count();
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["layers"][0]["build"]["stepRate"],
        "1/4T"
    );

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": 1 }),
    );
    assert_eq!(
        runner.active_layer().behavior_config["randomCellsPerTick"],
        1
    );

    let spawn_aux_index = (0..runner.aux_bindings.len())
        .find(|index| {
            runner
                .effective_aux_slot(*index)
                .press
                .as_ref()
                .map(|press| {
                    matches!(
                        press.action,
                        NativeMenuAction::BehaviorAction(ref action) if action == "spawnRandom"
                    )
                })
                .unwrap_or(false)
        })
        .unwrap();

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": format!("aux{}", spawn_aux_index + 1) }),
    );
    let after = runner
        .active_engine()
        .model()
        .unwrap()
        .tiles
        .iter()
        .filter(|tile| **tile)
        .count();

    assert!(after >= before);
    assert_eq!(runner.display.toast.as_ref().unwrap().message, "L1 Spawn");
}

#[test]
pub(crate) fn behavior_row_uses_the_behavior_layout_for_caps_hints_and_turns() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner.menu.open_labels(&["Build", "L1: life"]);
    runner.menu.select_label("Beh.: life");

    let snapshot = snapshot_from(&runner.messages_with_snapshot().unwrap());
    let lines = snapshot["display"]["lines"].as_array().unwrap();
    assert!(lines
        .iter()
        .any(|line| line.as_str().unwrap_or_default().starts_with("1-Step Rate")));
    let hints = runner.aux_hints();
    assert_eq!(hints.normal[0].turn.as_ref().unwrap().text, "Step");
    assert_eq!(hints.normal[1].turn.as_ref().unwrap().text, "L1 Count");

    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    assert!(!snapshot_from(&messages)["display"]
        .to_string()
        .contains("No binding"));
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["layers"][0]["build"]["stepRate"],
        "1/4T"
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": 1 }),
    );
    assert_eq!(
        runner.active_layer().behavior_config["randomCellsPerTick"],
        1
    );
    assert_eq!(runner.menu.current_label(), Some("Beh.: life"));
}

#[test]
fn shapes_rows_map_life_spawn_interval_and_shape_to_the_aux_encoders() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    select_behavior(&mut runner, "shapes");
    runner.menu.open_labels(&["Build", "L1: shapes"]);
    runner.menu.select_label("Lifespan");
    let _ = runner.messages_with_snapshot().unwrap();

    let hints = runner.aux_hints();
    assert_eq!(hints.normal[1].turn.as_ref().unwrap().text, "L1 Life");
    assert_eq!(hints.normal[2].turn.as_ref().unwrap().text, "L1 Interval");
    assert_eq!(hints.shift[0].turn.as_ref().unwrap().text, "L1 Shape");

    let lifespan = runner.active_layer().behavior_config["lifespan"].as_i64();
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": 1 }),
    );
    assert_eq!(
        runner.active_layer().behavior_config["lifespan"].as_i64(),
        Some(lifespan.unwrap_or(3) + 1)
    );
    let shapes = |runner: &NativeRunner| match runner.active_layer().engine.state() {
        platform_core::NativeBehaviorState::Shapes(state) => {
            (state.pulses.len(), state.pulse_shape.clone())
        }
        _ => panic!("layer 1 is not shapes"),
    };
    let before = shapes(&runner).0;
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux3" }),
    );
    assert_eq!(runner.display.toast.as_ref().unwrap().message, "L1 Spawn");
    assert_eq!(shapes(&runner).0, before + 1);

    assert_eq!(shapes(&runner).1, "ring");
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": true }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": false }),
    );
    assert_eq!(shapes(&runner).1, "filled");
}

#[test]
pub(crate) fn auto_map_gives_the_looper_length_punch_and_clear() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "looper".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.rebuild_menu();
    runner.menu.open_labels(&["Build", "L1: looper"]);
    let length = runner.active_layer().behavior_config["length"].as_i64();
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": 1 }),
    );
    assert_eq!(
        runner.active_layer().behavior_config["length"].as_i64(),
        length.map(|length| length + 1)
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux2" }),
    );
    assert!(runner
        .display
        .toast
        .as_ref()
        .unwrap()
        .message
        .starts_with("Looper: "));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux3" }),
    );
    assert_eq!(runner.display.toast.as_ref().unwrap().message, "L1 Clear");
}
