use super::*;
mod link;
mod link_arp;
mod link_arp_config;
mod link_dedupe;

#[test]
pub(crate) fn interpreting_behavior_grid_press_and_release_emit_musical_events() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].note_off_cuts = true;

    let press = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();
    let release = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_release", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();

    assert!(musical_note_ons(&press).iter().any(|(_, note)| *note > 0));
    assert!(release.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events }
            if events.iter().any(|event| matches!(event, platform_core::MusicalEvent::NoteOff { .. }))
    )));
}

#[test]
pub(crate) fn keys_with_hold_note_behavior_sustains_until_release() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    assert!(runner.menu.focus_item_key("instruments.0.noteBehavior"));
    runner.menu.state.editing = true;
    let _ = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
            request_snapshot: None,
        })
        .unwrap();
    assert_eq!(runner.instruments[0].note_behavior, NoteBehavior::Hold);

    let press = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();
    assert!(press.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events }
            if events.iter().any(|event| matches!(event, platform_core::MusicalEvent::NoteOn { duration_ms: None, .. }))
    )));

    let release = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_release", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();
    assert!(release.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events }
            if events.iter().any(|event| matches!(event, platform_core::MusicalEvent::NoteOff { .. }))
    )));
}

#[test]
pub(crate) fn input_events_while_paused_false_suppresses_paused_grid_events() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.input_events_while_paused = false;

    let paused_press = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    let playing_press = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 3, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();

    assert!(musical_note_ons(&paused_press).is_empty());
    assert!(musical_note_ons(&playing_press)
        .iter()
        .any(|(_, note)| *note > 0));
}

#[test]
pub(crate) fn trigger_probability_zero_suppresses_input_transition_events() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Zero;
    runner.refresh_active_interpretation_profile();

    let press = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();

    assert!(musical_note_ons(&press).is_empty());
}

#[test]
pub(crate) fn none_trigger_targets_do_not_apply_runtime_modulation() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    bind_x_to_instrument_volume(&mut runner);
    runner.instruments[0].volume = 10;
    runner.layers[0].link.activate_action = TriggerAction::None;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();

    let press = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 7, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();

    assert!(musical_note_ons(&press).is_empty());
    assert_eq!(runner.instruments[0].volume, 10);
}

#[test]
pub(crate) fn probability_suppressed_events_do_not_apply_runtime_modulation() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    bind_x_to_instrument_volume(&mut runner);
    runner.instruments[0].volume = 10;
    runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Zero;
    runner.refresh_active_interpretation_profile();

    let press = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 7, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();

    assert!(musical_note_ons(&press).is_empty());
    assert_eq!(runner.instruments[0].volume, 10);
}

#[test]
/// With Note Preview off a press only changes the grid; Keys and the Looper, played by hand,
/// still play their presses.
pub(crate) fn note_preview_false_suppresses_input_transition_events() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.note_preview = false;
    runner.refresh_active_interpretation_profile();

    let press = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();

    assert!(musical_note_ons(&press).is_empty());
}

/// Keys is played by hand: its presses sound with Note Preview off too, as a behavior pick sets it.
#[test]
pub(crate) fn keys_play_their_presses_with_note_preview_off() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.select_behavior("keys").unwrap();
    assert!(!runner.layers[0].link.note_preview);
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert!(!musical_note_ons(&press).is_empty());
}

#[test]
pub(crate) fn trigger_probability_custom_zero_tile_suppresses_transport_events() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.layer_algorithm_step_pulses[runner.active_layer_index] = 24;
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.scan_unit = "1/4".into();
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Custom;
    runner.layers[0].trigger_probability_map[2] = TileProbability::Zero;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();

    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 0 }),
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

    assert!(musical_note_ons(&messages).is_empty());
}

#[test]
pub(crate) fn scanned_note_on_events_apply_runtime_modulation() {
    let mut runner = scanning_sequencer_runner();
    bind_x_to_instrument_volume(&mut runner);
    runner.instruments[0].volume = 10;
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_active_mapping_config();

    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 7, "y": 0 }),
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

    assert!(!musical_note_ons(&messages).is_empty());
    assert_eq!(runner.instruments[0].volume, 100);
}

#[test]
pub(crate) fn a_sequencer_press_plays_only_with_note_preview_on() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    let previewed = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();
    assert!(previewed
        .iter()
        .any(|message| matches!(message, RunnerMessage::MusicalEvents { .. })));
    runner.layers[0].link.note_preview = false;
    runner.refresh_active_interpretation_profile();

    let messages = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 4, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();

    assert!(!messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::MusicalEvents { .. })));
}

#[test]
pub(crate) fn grid_state_edit_emits_deferred_auto_save_when_enabled() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.auto_save_default = true;

    let messages = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();

    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if matches!(
                effects.as_slice(),
                [RuntimePlatformEffect::StoreSaveDefault { mode, .. }]
                    if matches!(mode, Some(crate::DefaultSaveMode::Deferred))
            )
    )));
}

#[test]
pub(crate) fn scan_progress_overlay_is_dim_white_and_preserves_live_tile_color() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.test_set_midi_enabled(true);
    runner.transport.layer_ticks[runner.active_layer_index] = 0;
    runner.refresh_active_interpretation_profile();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 0, "y": 0 }),
            request_snapshot: None,
        })
        .unwrap();
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    runner.send(HostMessage::MidiRealtimeStart).unwrap();

    let snapshot = runner.snapshot().unwrap();
    let tiles = led_tiles(&snapshot);
    let scanned_live = tiles[display_index(0, 0)].as_object().unwrap();
    let scanned_empty = tiles[display_index(1, 0)].as_object().unwrap();

    assert!(scanned_live["r"].as_i64().unwrap() > 0);
    assert!(scanned_live["g"].as_i64().unwrap() > 0);
    assert!(scanned_live["b"].as_i64().unwrap() > 0);
    let empty_r = scanned_empty["r"].as_i64().unwrap();
    let empty_g = scanned_empty["g"].as_i64().unwrap();
    let empty_b = scanned_empty["b"].as_i64().unwrap();
    assert!((empty_r - empty_b).abs() < 20);
    assert!((empty_g - empty_b).abs() < 20);
    assert!(empty_b < 80);
}

#[test]
pub(crate) fn switching_active_layer_preserves_current_layer_engine_state() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[1].behavior_id = "sequencer".into();
    runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
            request_snapshot: None,
        })
        .unwrap();

    runner.select_active_layer(1).unwrap();
    runner.select_active_layer(0).unwrap();

    let model = runner.active_engine().model().unwrap();
    assert!(model.tiles[platform_core::grid_index(2, 3)]);
}

#[test]
pub(crate) fn reverse_scan_direction_starts_from_last_lane() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.scan_direction = ScanDirection::Reverse;
    runner.transport.layer_ticks[runner.active_layer_index] = 0;
    runner.refresh_active_interpretation_profile();

    let snapshot = runner.snapshot().unwrap();
    let tiles = led_tiles(&snapshot);
    let bottom_row = tiles[display_index(0, 0)].as_object().unwrap();
    let top_row = tiles[display_index(0, GRID_HEIGHT - 1)]
        .as_object()
        .unwrap();

    assert!(top_row["r"].as_i64().unwrap() > bottom_row["r"].as_i64().unwrap());
}

#[test]
pub(crate) fn scan_sections_limit_overlay_to_current_section_lane() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.scan_sections = 2;
    runner.transport.layer_ticks[runner.active_layer_index] = 0;
    runner.refresh_active_interpretation_profile();

    let snapshot = runner.snapshot().unwrap();
    let tiles = led_tiles(&snapshot);
    let in_section = tiles[display_index(3, 0)].as_object().unwrap();
    let out_of_section = tiles[display_index(4, 0)].as_object().unwrap();

    assert!(in_section["r"].as_i64().unwrap() > out_of_section["r"].as_i64().unwrap());
}

#[test]
pub(crate) fn link_scan_menu_keeps_only_the_scan_line_rows() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.menu.rebuild(runner.menu_config());
    let layer = runner.menu.root.children[1]
        .children
        .iter()
        .find(|item| item.label.starts_with("L1:"))
        .unwrap();
    let scan_group = layer
        .children
        .iter()
        .find(|item| item.label == "Scanning")
        .unwrap();
    let labels = scan_group
        .children
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();

    assert_eq!(
        labels,
        [
            "Scan Mode",
            "Scan Axis",
            "Scan Unit",
            "Scan Dir",
            "Sections",
            "Lanes"
        ]
    );
}

fn bind_x_to_instrument_volume(runner: &mut NativeRunner) {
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
        invert: false,
    });
}

fn scanning_sequencer_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.layer_algorithm_step_pulses[runner.active_layer_index] = 24;
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.scan_unit = "1/4".into();
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    runner
}
