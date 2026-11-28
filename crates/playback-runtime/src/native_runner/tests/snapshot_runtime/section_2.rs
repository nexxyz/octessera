use super::*;

#[test]
pub(crate) fn transport_tick_advances_multiple_configured_layers() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.layer_algorithm_step_pulses[runner.active_layer_index] = 24;
    runner.layers[1].behavior_id = "sequencer".into();
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.activate_slot = 0;
    runner.layers[0].link.stable_slot = 0;
    runner.layers[1].link.scan_mode = ScanMode::Scanning;
    runner.layers[1].link.activate_slot = 1;
    runner.layers[1].link.stable_slot = 1;
    runner.layers[1].link.note_preview = true;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 0, "y": 0 }),
            request_snapshot: None,
        })
        .unwrap();
    runner.select_active_layer(1).unwrap();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 0, "y": 0 }),
            request_snapshot: None,
        })
        .unwrap();

    let messages = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 24,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
    let notes = musical_note_ons(&messages);

    assert!(notes.iter().any(|(channel, _)| *channel == 0));
    assert!(notes.iter().any(|(channel, _)| *channel == 1));
}

#[test]
pub(crate) fn inactive_layer_transport_tick_applies_param_modulation() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[1].behavior_id = "sequencer".into();
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.activate_slot = 0;
    runner.layers[0].link.stable_slot = 0;
    runner.layers[0].link.note_preview = false;
    runner.refresh_active_interpretation_profile();
    runner.layers[0].param_mods.x[0] = Some(NativeParamBinding {
        key: "instruments.0.mixer.volume".into(),
        label: Some("Volume".into()),
        kind: "number".into(),
        min: Some(0.0),
        max: Some(100.0),
        step: Some(1.0),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: true,
    });
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 0, "y": 0 }),
            request_snapshot: None,
        })
        .unwrap();
    runner.instruments[0].volume = 0;
    runner.select_active_layer(1).unwrap();

    runner
        .send(HostMessage::TransportPulseStep {
            pulses: 24,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();

    assert_eq!(runner.active_layer_index, 1);
    assert_eq!(runner.instruments[0].volume, 100);
}

#[test]
pub(crate) fn native_snapshot_reserves_bottom_oled_row_for_status() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .menu
        .open_labels(&["Shape", "Instruments", "I1: Synth direct", "Synth", "Osc 1"]);
    runner.menu.select_label("Wave");
    let snapshot = runner.snapshot().unwrap();

    assert!(snapshot["display"]["lines"].as_array().unwrap().len() <= 6);
}

#[test]
pub(crate) fn native_snapshot_led_payload_is_flat_rgb() {
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let snapshot = runner.snapshot().unwrap();

    assert!(snapshot["leds"].get("cells").is_none());
    assert_eq!(snapshot["leds"]["width"], GRID_WIDTH);
    assert_eq!(snapshot["leds"]["height"], GRID_HEIGHT);
    assert_eq!(
        snapshot["leds"]["rgb"].as_array().unwrap().len(),
        GRID_WIDTH * GRID_HEIGHT * 3
    );
}

#[test]
pub(crate) fn regular_menu_snapshot_keeps_seven_body_rows_above_reserved_status() {
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let snapshot = runner.snapshot().unwrap();

    assert_eq!(snapshot["display"]["lines"].as_array().unwrap().len(), 6);
}

#[test]
pub(crate) fn scan_unit_advances_scanning_before_full_note_step_rate() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.layer_algorithm_step_pulses[runner.active_layer_index] = 96;
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.scan_unit = "1/4".into();
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 0, "y": 0 }),
            request_snapshot: None,
        })
        .unwrap();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 0, "y": 1 }),
            request_snapshot: None,
        })
        .unwrap();

    let first = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 24,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
    let second = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 24,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();

    assert_ne!(musical_note_ons(&first), musical_note_ons(&second));
}

#[test]
pub(crate) fn sequencer_grid_state_is_serialized_and_rehydrated_for_all_layers() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();
    runner.select_active_layer(1).unwrap();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 4, "y": 5 }),
            request_snapshot: None,
        })
        .unwrap();
    let payload = runner.config_payload();

    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_config_payload(payload).unwrap();
    loaded.select_active_layer(0).unwrap();
    assert!(loaded.active_engine().model().unwrap().tiles[platform_core::grid_index(2, 3)]);
    loaded.select_active_layer(1).unwrap();
    assert!(loaded.active_engine().model().unwrap().tiles[platform_core::grid_index(4, 5)]);
}

#[test]
pub(crate) fn grid_state_is_always_saved_and_the_old_save_grid_state_key_is_ignored() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();
    let mut payload = runner.config_payload();

    assert!(payload["runtimeConfig"]["layers"][0]["build"]
        .get("saveGridState")
        .is_none());
    assert!(!payload["runtimeConfig"]["layers"][0]["build"]["savedState"].is_null());
    assert!(payload["runtimeConfig"]["layers"][0]["build"]["savedState"]["generation"].is_null());
    assert!(payload["runtimeConfig"]["layers"][0]["build"]["savedState"]["tickCounter"].is_null());

    payload["runtimeConfig"]["layers"][0]["build"]["saveGridState"] = json!(false);
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_config_payload(payload).unwrap();

    assert!(loaded.active_engine().model().unwrap().tiles[platform_core::grid_index(2, 3)]);
    assert!(
        loaded.config_payload()["runtimeConfig"]["layers"][0]["build"]
            .get("saveGridState")
            .is_none()
    );
}
