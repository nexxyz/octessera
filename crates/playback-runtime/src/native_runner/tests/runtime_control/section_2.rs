use super::*;

#[test]
pub(crate) fn shift_space_stops_internal_and_external_arms_resync() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.current_ppqn_pulse = 48;
    runner.transport.layer_clocks[runner.active_layer_index]
        .behavior
        .ticks = 5;
    runner.display.ui.shift_held = true;

    let stopped = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    assert_eq!(runner.transport.current_ppqn_pulse, 0);
    assert!(stopped.iter().all(|message| !matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects == &vec![RuntimePlatformEffect::MidiPanic]
    )));

    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.current_ppqn_pulse = 48;
    runner.transport.sync_source = SyncSource::External;
    let resync = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    assert_eq!(snapshot_from(&resync)["transport"]["ppqnPulse"], 48);
    assert!(matches!(
        resync.last(),
        Some(RunnerMessage::RuntimeStatus { status }) if status.pending_resync
    ));
}

#[test]
pub(crate) fn external_resync_splits_clock_batch_at_measure_boundary() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::External;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.current_ppqn_pulse = 95;
    runner.transport.layer_clocks[0].behavior.pulses = 5;
    runner.transport.layer_clocks[runner.active_layer_index]
        .behavior
        .ticks = 7;
    runner.transport.pending_resync = true;
    let grid_before = runner.active_engine().model().unwrap().tiles;

    let messages = runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 2,
            arrival: None,
        })
        .unwrap();

    assert_eq!(runner.transport.current_ppqn_pulse, 1);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    assert!(!runner.transport.pending_resync);
    assert_eq!(
        runner.transport.layer_clocks[runner.active_layer_index]
            .behavior
            .ticks,
        1
    );
    assert_eq!(runner.transport.layer_clocks[0].behavior.pulses, 1);
    assert_ne!(runner.active_engine().model().unwrap().tiles, grid_before);
    assert!(matches!(
        messages.last(),
        Some(RunnerMessage::RuntimeStatus { status })
            if status.current_ppqn_pulse == 1
                && !status.pending_resync
                && status.transport == RuntimeTransportState::Playing
    ));
}

#[test]
pub(crate) fn shift_back_keeps_drawn_sequencer_steps() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert!(runner.active_engine().model().unwrap().tiles[platform_core::grid_index(2, 3)]);
    runner.display.ui.shift_held = true;

    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));

    assert!(runner.active_engine().model().unwrap().tiles[platform_core::grid_index(2, 3)]);
    let toast = runner.display.toast.as_ref().unwrap();
    assert_eq!(toast.message, "L1 restarted");
}

#[test]
pub(crate) fn trigger_probability_grid_editor_cycles_tile_row_and_column() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.grid_assign = Some(GridAssign::TriggerProbability(0));
    runner.layers[0].trigger_probability_map = [TileProbability::Zero; GRID_WIDTH * GRID_HEIGHT];

    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert_eq!(
        runner.layers[0].trigger_probability_map[3 * GRID_WIDTH + 2],
        TileProbability::Low
    );

    runner.display.ui.shift_held = true;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 1, "y": 4 }));
    assert!(
        runner.layers[0].trigger_probability_map[4 * GRID_WIDTH..5 * GRID_WIDTH]
            .iter()
            .all(|value| *value == TileProbability::Low)
    );

    runner.display.ui.shift_held = false;
    runner.display.ui.combined_modifier_held = true;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 6, "y": 1 }));
    assert!((0..GRID_HEIGHT).all(
        |y| runner.layers[0].trigger_probability_map[y * GRID_WIDTH + 6] == TileProbability::Low
    ));
}

#[test]
pub(crate) fn the_probability_map_lights_green_low_to_magenta_always() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.grid_assign = Some(GridAssign::TriggerProbability(0));
    runner.layers[0].trigger_probability_map = [TileProbability::Zero; GRID_WIDTH * GRID_HEIGHT];

    let mut shown = Vec::new();
    for _ in 0..4 {
        shown.push(led_tiles(&runner.snapshot().unwrap())[display_index(2, 3)].clone());
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    }

    use platform_core::palette::{BLACK, GREEN, MAGENTA, YELLOW};
    assert_eq!(shown, [BLACK, GREEN, YELLOW, MAGENTA].map(led_rgb));
}

#[test]
pub(crate) fn the_velocity_rows_set_their_instruments_shape() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("instruments.0.velocityScalePct"));
    runner.menu.state.editing = true;
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -4, "id": "main" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_eq!(runner.instruments[0].velocity_shape.scale_pct, 80);

    assert!(runner.menu.focus_item_key("instruments.0.velocityCurve"));
    runner.menu.state.editing = true;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 2, "id": "main" }),
    );
    assert_eq!(
        runner.instruments[0].velocity_shape.curve,
        platform_core::VelocityCurve::Hard
    );
}

#[test]
pub(crate) fn internal_midi_start_stop_follows_only_with_follow_start_stop_on() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::Internal;

    runner.midi.respond_to_start_stop = false;
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    runner.send(HostMessage::MidiRealtimeContinue).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);

    runner.midi.respond_to_start_stop = true;
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);

    runner.midi.respond_to_start_stop = false;
    runner.send(HostMessage::MidiRealtimeStop).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);

    runner.midi.respond_to_start_stop = true;
    runner.send(HostMessage::MidiRealtimeStop).unwrap();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
}

#[test]
fn factory_patch_forgets_the_loaded_preset_so_save_cannot_overwrite_it() {
    use crate::native_menu::PlatformAction;
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.patch_store.current_preset_name = Some("Alpha".into());
    runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(
            PlatformAction::FactoryLoad,
        ))
        .unwrap();
    assert!(runner
        .apply_due_menu_key(std::time::Instant::now() + std::time::Duration::from_secs(1))
        .unwrap());

    assert_eq!(runner.patch_store.current_preset_name, None);
    let saved = runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(
            PlatformAction::PresetSaveCurrent,
        ))
        .unwrap();
    assert_eq!(saved, None);
}
