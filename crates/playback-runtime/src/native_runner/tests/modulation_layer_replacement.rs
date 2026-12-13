use super::*;

#[test]
pub(crate) fn keyed_behavior_menu_leaf_recomposes_with_one_target_replacement() {
    let mut runner = brain_target_runner();
    let key = "layers.1.build.behaviorConfig.randomSeedCells";
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.touch = NativeXyTouch {
        x: 1.0,
        y: 0.5,
        display_x: 1.0,
        display_y: 0.5,
        active: true,
    };
    runner.xy.x_binding = Some(number_binding(key, "Seed Tiles", 0.0, 20.0, 1.0));
    runner.refresh_xy_runtime_sources();
    runner.process_dirty_modulation_step(false).unwrap();
    assert_eq!(
        runner.layers[1].engine.serialized_state().unwrap()["randomSeedCells"],
        20
    );
    runner.layer_behavior_rebuilds = 0;

    assert!(runner.menu.focus_item_key(key));
    runner.menu.state.editing = true;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -1, "id": "main" }),
    );

    assert_eq!(runner.layer_behavior_rebuilds, 1);
    let edited = runner.menu.number_for_key(key).unwrap();
    assert_eq!(
        runner.layers[1].engine.serialized_state().unwrap()["randomSeedCells"],
        edited
    );
    runner.set_param_binding_target("xy:x", None);
    assert_eq!(
        runner.layers[1].engine.serialized_state().unwrap()["randomSeedCells"],
        edited
    );
}

#[test]
pub(crate) fn aux_behavior_turn_takes_over_a_held_value_with_one_replacement() {
    let mut runner = brain_target_runner();
    let key = "layers.1.build.behaviorConfig.randomSeedCells";
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.touch = NativeXyTouch {
        x: 0.5,
        y: 0.5,
        display_x: 1.0,
        display_y: 0.5,
        active: true,
    };
    runner.xy.x_binding = Some(number_binding(key, "Seed Tiles", 0.0, 20.0, 1.0));
    runner.refresh_xy_runtime_sources();
    runner.process_dirty_modulation_step(false).unwrap();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some(key.into()),
        press_action: None,
    });
    runner.layer_behavior_rebuilds = 0;
    let base_before = runner.menu.number_for_key(key).unwrap();

    runner.handle_aux_turn(0, 1).unwrap();

    assert_eq!(runner.layer_behavior_rebuilds, 1);
    assert_eq!(
        runner.layers[1].behavior_config["randomSeedCells"],
        base_before + 1
    );
    assert_eq!(
        runner.layers[1].engine.serialized_state().unwrap()["randomSeedCells"],
        base_before + 1
    );
    assert!(!runner
        .modulation_process
        .has_source(crate::native_runner::modulation::source::ModulationSourceId::play_x()));
}

#[test]
pub(crate) fn physical_aux_turn_takes_over_its_held_target_only() {
    let mut runner = brain_target_runner();
    runner
        .messages_with_snapshot()
        .expect("initial runtime snapshot");
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.touch = NativeXyTouch {
        x: 0.5,
        y: 0.5,
        display_x: 0.5,
        display_y: 0.5,
        active: true,
    };
    let key = "layers.1.build.behaviorConfig.randomSeedCells";
    runner.xy.x_binding = Some(number_binding(key, "Seed Tiles", 0.0, 20.0, 1.0));
    runner.refresh_xy_runtime_sources();
    runner.process_dirty_modulation_step(false).unwrap();
    assert_eq!(runner.layers[1].behavior_config["randomSeedCells"], 10);

    bind_aux_turn_physical(&mut runner, key, false);
    let base_before = runner.menu.number_for_key(key).unwrap();
    runner.config_dirty = false;
    runner.dirty_revision = None;
    runner.pending.pending_autosave_payload_due_at = None;
    runner.pending.pending_save_revision = None;
    runner.fast_autosave_marks = 0;
    runner.behavior_state_serialization_calls.set(0);
    runner.layer_behavior_rebuilds = 0;
    runner.auto_save_default = true;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.layer_ticks[runner.active_layer_index] = 17;
    runner.transport.current_ppqn_pulse = 42;
    let transport_before = runner.transport.clone();
    let unrelated_layer_before = runner.active_engine().state().clone();
    let menu_rebuilds_before = runner.menu.rebuild_count;

    let first = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    assert_eq!(runner.layer_behavior_rebuilds, 1);
    assert_eq!(runner.fast_autosave_marks, 1);
    assert_eq!(
        runner.layers[1].behavior_config["randomSeedCells"],
        base_before + 1
    );
    assert_eq!(
        runner.active_engine().state().clone(),
        unrelated_layer_before
    );
    assert_eq!(runner.transport, transport_before);
    assert_eq!(runner.menu.rebuild_count, menu_rebuilds_before);
    assert!(!runner
        .modulation_process
        .has_source(crate::native_runner::modulation::source::ModulationSourceId::play_x()));
    assert!(!runner.modulation_process.base_discrete.contains_key(key));
    assert!(runner.pending.pending_autosave_payload_due_at.is_some());
    assert!(runner.pending.pending_save_revision.is_none());
    assert_eq!(runner.behavior_state_serialization_calls.get(), 0);
    assert!(first.iter().all(|message| !matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveDefault { .. }
            ))
    )));

    let second = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    assert_eq!(runner.layer_behavior_rebuilds, 2);
    assert_eq!(runner.fast_autosave_marks, 2);
    assert_eq!(runner.transport, transport_before);
    assert_eq!(runner.menu.rebuild_count, menu_rebuilds_before);
    assert_eq!(runner.behavior_state_serialization_calls.get(), 0);
    assert!(second.iter().all(|message| !matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveDefault { .. }
            ))
    )));

    runner.make_deferred_work_due_now();
    let flushed = runner.flush_deferred_menu_apply().unwrap();
    let saves = flushed
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::PlatformEffects { effects } => effects.iter(),
            _ => [].iter(),
        })
        .filter_map(|effect| match effect {
            RuntimePlatformEffect::StoreSaveDefault { payload, mode } => Some((payload, *mode)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0].1, Some(crate::DefaultSaveMode::Deferred));
    assert_eq!(
        saves[0].0["runtimeConfig"]["layers"][1]["build"]["behaviorConfig"]["randomSeedCells"],
        base_before + 2
    );
    assert!(runner.behavior_state_serialization_calls.get() > 0);
}

#[test]
pub(crate) fn physical_aux_binding_selection_keeps_normal_and_shifted_turn_banks() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let normal_key = "layers.0.build.behaviorConfig.randomCellsPerTick";
    let shifted_key = "layers.0.build.behaviorConfig.randomTickInterval";

    bind_aux_turn_physical(&mut runner, normal_key, false);
    bind_aux_turn_physical(&mut runner, shifted_key, true);

    assert_eq!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some(normal_key)
    );
    assert_eq!(
        runner.shift_aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some(shifted_key)
    );
}

fn bind_aux_turn_physical(runner: &mut NativeRunner, key: &str, shifted: bool) {
    assert!(runner.menu.focus_item_key(key));
    if shifted {
        device_input(runner, json!({ "type": "button_shift", "pressed": true }));
    }
    device_input(runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    device_input(runner, json!({ "type": "button_fn", "pressed": false }));
    if shifted {
        device_input(runner, json!({ "type": "button_shift", "pressed": false }));
    }
}

/// Life's Interval held by the XY pad is set on the running world: the cells drawn by hand stay,
/// no new engine is built and no sounding note is drained, and the next steps spawn at it.
#[test]
pub(crate) fn a_modulated_spawn_interval_keeps_the_life_world() {
    let mut runner = brain_target_runner();
    let key = "layers.0.build.behaviorConfig.randomTickInterval";
    for (x, y) in [(1, 1), (2, 1), (3, 1), (6, 6)] {
        grid_tap(&mut runner, x, y);
    }
    let cells = runner.layers[0].engine.serialized_state().unwrap()["cells"].clone();
    runner.layer_behavior_rebuilds = 0;
    runner.test_layer_drains.clear();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.touch = NativeXyTouch {
        x: 1.0,
        y: 0.5,
        display_x: 1.0,
        display_y: 0.5,
        active: true,
    };
    runner.xy.x_binding = Some(number_binding(key, "Interval", 1.0, 20.0, 1.0));
    runner.refresh_xy_runtime_sources();
    runner.process_dirty_modulation_step(false).unwrap();

    let state = runner.layers[0].engine.serialized_state().unwrap();
    assert_eq!(state["randomTickInterval"], 20);
    assert_eq!(runner.layers[0].behavior_config["randomTickInterval"], 20);
    assert_eq!(state["cells"], cells);
    assert_eq!(runner.layer_behavior_rebuilds, 0);
    assert!(runner.test_layer_drains.is_empty());
}

/// A modulation pass that holds Blob Count at the lamp's setting leaves the blobs a press added
/// since.
#[test]
pub(crate) fn a_held_blob_count_leaves_a_pressed_in_lava_blob_alone() {
    let mut runner = brain_target_runner();
    runner.select_layer_behavior(1, "lava_lamp").unwrap();
    let held = [("blobCount", 5), ("heatPct", 0), ("mergePct", 0)]
        .map(|(field, value)| (field.to_string(), json!(value)));
    assert!(runner
        .apply_layer_behavior_config_deltas_from_modulation(1, &held)
        .unwrap());
    runner.layers[1].engine.tick().unwrap();
    runner.layers[1]
        .engine
        .on_input(DeviceInput::GridPress { x: 3, y: 3 })
        .unwrap();

    assert!(!runner
        .apply_layer_behavior_config_deltas_from_modulation(1, &held)
        .unwrap());
    runner.layers[1].engine.tick().unwrap();

    assert_eq!(
        runner.layers[1].engine.serialized_state().unwrap()["activeCount"],
        6
    );
}

/// A held row the world must start over for, Pong's Paddle Size, still rebuilds the layer once
/// and keeps the new value in its settings.
#[test]
pub(crate) fn a_modulated_row_the_world_cannot_take_live_rebuilds_the_layer() {
    let mut runner = brain_target_runner();
    runner.select_layer_behavior(1, "pong").unwrap();
    let key = "layers.1.build.behaviorConfig.paddleSize";
    runner.layer_behavior_rebuilds = 0;
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.touch = NativeXyTouch {
        x: 1.0,
        y: 0.5,
        display_x: 1.0,
        display_y: 0.5,
        active: true,
    };
    runner.xy.x_binding = Some(number_binding(key, "Paddle Size", 2.0, 4.0, 1.0));
    runner.refresh_xy_runtime_sources();
    runner.process_dirty_modulation_step(false).unwrap();

    assert_eq!(runner.layer_behavior_rebuilds, 1);
    assert_eq!(runner.layers[1].behavior_config["paddleSize"], 4);
    assert_eq!(
        runner.layers[1].engine.serialized_state().unwrap()["paddleSize"],
        4
    );
}
