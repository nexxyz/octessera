use super::*;

#[test]
pub(crate) fn behavior_target_picker_uses_each_layers_behavior_and_prunes_none() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].behavior_id = "none".into();
    runner.layers[2].behavior_id = "brain".into();
    runner.layers[2].behavior_config = json!({ "randomSeedCells": 4 });

    let config = runner.menu_config();

    assert!(config.behavior_target_items[0].is_empty());
    assert!(contains_key_recursive(
        &config.behavior_target_items[2],
        "layers.2.algorithmStep"
    ));
    assert!(contains_key_recursive(
        &config.behavior_target_items[2],
        "layers.2.build.behaviorConfig.randomSeedCells"
    ));
    assert!(!contains_key_recursive(
        &config.behavior_target_items[2],
        "layers.0.build.behaviorConfig.randomCellsPerTick"
    ));
}

#[test]
pub(crate) fn build_layer_menu_uses_selected_layers_behavior_params() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[2].behavior_id = "brain".into();
    runner.layers[2].name = "brain".into();
    runner.layers[2].behavior_config = json!({ "randomSeedCells": 4 });
    runner.menu.rebuild(runner.menu_config());

    let _ = runner.menu.press();
    runner.menu.select_label("L3: brain");
    let _ = runner.menu.press();
    let snapshot = runner.menu.snapshot();

    assert_eq!(snapshot.path, "/B/L3: brain");
    assert!(snapshot
        .lines
        .iter()
        .any(|line| line.contains("Fire Threshold")));
    assert!(snapshot
        .lines
        .iter()
        .any(|line| line.contains("Seed Interval")));
    assert!(!snapshot
        .lines
        .iter()
        .any(|line| line.contains("Spawn Interval")));
}

#[test]
pub(crate) fn aux_turn_generated_per_layer_behavior_targets_updates_stored_config() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[2].behavior_id = "brain".into();
    runner.layers[2].behavior_config = json!({ "randomSeedCells": 4 });
    runner.transport.layer_algorithm_step_pulses[2] = 24;
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("layers.2.algorithmStep".into()),
        press_action: None,
    });
    runner.aux_bindings[1] = Some(NativeAuxBinding {
        turn_key: Some("layers.2.build.behaviorConfig.randomSeedCells".into()),
        press_action: None,
    });

    runner.handle_aux_turn(0, 1).unwrap();
    runner.handle_aux_turn(1, 1).unwrap();

    assert_eq!(runner.transport.layer_algorithm_step_pulses[2], 32);
    assert_eq!(runner.layers[2].behavior_config["randomSeedCells"], 5);
    assert!(runner.config_dirty);
    assert!(runner.pending.pending_autosave_payload_due_at.is_some());
}

#[test]
pub(crate) fn keyed_layer_algorithm_step_rebases_held_discrete_source() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    let key = "algorithmStep";
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.touch = NativeXyTouch {
        x: 1.0,
        y: 0.5,
        display_x: 1.0,
        display_y: 0.5,
        active: true,
    };
    runner.xy.x_binding = Some(NativeParamBinding {
        key: "layers.0.algorithmStep".into(),
        label: Some("Step Rate".into()),
        kind: "enum".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: crate::timing_units::NOTE_UNIT_OPTIONS
            .iter()
            .copied()
            .map(String::from)
            .collect(),
        invert: false,
    });
    runner.refresh_xy_runtime_sources();
    runner.process_dirty_modulation_step(false).unwrap();
    let held_step = crate::timing_units::note_unit_to_pulses("1/1");
    assert_eq!(
        runner.layer_step_rate_pulses(runner.active_layer_index),
        held_step
    );
    assert_eq!(runner.menu.value_for_key(key).as_deref(), Some("1/1"));

    assert!(runner.menu.focus_item_key(key));
    runner.menu.state.editing = true;
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "encoder_turn", "delta": -1, "id": "main" }),
            request_snapshot: None,
        })
        .unwrap();
    let edited = crate::timing_units::note_unit_to_pulses(&runner.menu.value_for_key(key).unwrap());
    assert_ne!(edited, held_step);
    assert_eq!(
        runner.layer_step_rate_pulses(runner.active_layer_index),
        edited
    );

    runner.set_param_binding_target("xy:x", None);
    assert_eq!(
        runner.layer_step_rate_pulses(runner.active_layer_index),
        edited
    );
}

#[test]
pub(crate) fn unchanged_modulation_avoids_state_serialization_rebuild_and_autosave() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.select_layer_behavior(1, "brain").unwrap();
    runner.layers[1].behavior_config = json!({ "randomSeedCells": 4 });
    runner.xy.touch = NativeXyTouch {
        x: 0.5,
        y: 0.2,
        display_x: 0.5,
        display_y: 0.2,
        active: true,
    };
    runner.xy.y_binding = Some(NativeParamBinding {
        key: "layers.1.build.behaviorConfig.randomSeedCells".into(),
        label: Some("Spawn Count".into()),
        kind: "number".into(),
        min: Some(0.0),
        max: Some(20.0),
        step: Some(1.0),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    });
    runner.config_dirty = false;
    runner.pending.pending_autosave_payload_due_at = None;
    runner.behavior_state_serialization_calls.set(0);
    runner.layer_behavior_rebuilds = 0;
    runner.fast_autosave_marks = 0;

    for _ in 0..8 {
        runner.apply_runtime_modulation(&[], 0);
    }

    assert_eq!(runner.layers[1].behavior_config["randomSeedCells"], 4);
    assert!(!runner.config_dirty);
    assert!(runner.pending.pending_autosave_payload_due_at.is_none());
    assert_eq!(runner.behavior_state_serialization_calls.get(), 0);
    assert_eq!(runner.layer_behavior_rebuilds, 0);
    assert_eq!(runner.fast_autosave_marks, 0);
}

#[test]
pub(crate) fn per_layer_step_rate_xy_binding_round_trips_from_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["xy"]["x"] = json!({
        "key": "layers.2.algorithmStep",
        "label": "Step Rate",
        "kind": "enum",
        "options": ["1/32T", "1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4", "1/2T", "1/2", "1/1T", "1/1"]
    });

    runner.apply_config_payload(payload).unwrap();

    assert_eq!(
        runner.xy.x_binding.as_ref().unwrap().key,
        "layers.2.algorithmStep"
    );
}

#[test]
pub(crate) fn stale_bindings_to_none_behavior_layer_do_not_mutate_hidden_values() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[2].behavior_id = "none".into();
    runner.transport.layer_algorithm_step_pulses[2] = 24;
    runner.layers[2].behavior_config = json!({ "randomSeedCells": 4 });
    runner.xy.touch = NativeXyTouch {
        x: 1.0,
        y: 1.0,
        display_x: 1.0,
        display_y: 1.0,
        active: true,
    };
    runner.xy.x_binding = Some(NativeParamBinding {
        key: "layers.2.algorithmStep".into(),
        label: Some("Step Rate".into()),
        kind: "enum".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: crate::timing_units::NOTE_UNIT_OPTIONS
            .iter()
            .copied()
            .map(String::from)
            .collect(),
        invert: false,
    });
    runner.xy.y_binding = Some(NativeParamBinding {
        key: "layers.2.build.behaviorConfig.randomSeedCells".into(),
        label: Some("Spawn Count".into()),
        kind: "number".into(),
        min: Some(0.0),
        max: Some(20.0),
        step: Some(1.0),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    });

    runner.apply_runtime_modulation(&[], 0);

    assert_eq!(runner.transport.layer_algorithm_step_pulses[2], 24);
    assert_eq!(runner.layers[2].behavior_config["randomSeedCells"], 4);
    assert!(!runner.config_dirty);
}

#[test]
fn a_grid_mapped_build_step_rate_moves_its_layer_and_survives_a_reload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    assert!(runner.menu.focus_item_key("algorithmStep"));
    device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": true }),
    );
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 0 }));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 0 }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": false }),
    );
    let key = runner.layers[0].param_mods.x[0]
        .as_ref()
        .unwrap()
        .key
        .clone();

    let moved = runner.apply_param_binding_value(&key, json!("1/1"), &mut BTreeMap::new());
    assert!(moved);
    runner.select_active_layer(1).unwrap();
    runner.select_active_layer(0).unwrap();
    let whole = crate::timing_units::note_unit_to_pulses("1/1");
    assert_eq!(runner.layer_step_rate_pulses(0), whole);

    let mut reloaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    reloaded
        .apply_config_payload(runner.config_payload())
        .unwrap();
    assert_eq!(
        reloaded.layers[0].param_mods.x[0]
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some(key.as_str())
    );
}

pub(crate) fn contains_key_recursive(
    items: &[crate::native_menu::NativeMenuItem],
    key: &str,
) -> bool {
    items
        .iter()
        .any(|item| item.key.as_deref() == Some(key) || contains_key_recursive(&item.children, key))
}
