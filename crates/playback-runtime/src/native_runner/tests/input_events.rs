use super::*;
mod arp_instrument_edits;
mod link;
mod link_arp;
mod link_arp_config;
mod link_dedupe;
mod type_binding_focus;

#[test]
pub(crate) fn interpreting_behavior_grid_press_and_release_emit_musical_events() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].note_off_cuts = true;

    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );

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
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    assert_eq!(runner.instruments[0].note_behavior, NoteBehavior::Hold);

    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert!(press.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events }
            if events.iter().any(|event| matches!(event, platform_core::MusicalEvent::NoteOn { duration_ms: None, .. }))
    )));

    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    assert!(release.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { events }
            if events.iter().any(|event| matches!(event, platform_core::MusicalEvent::NoteOff { .. }))
    )));
}

/// A Keys press plays live whether the transport plays, is paused or stopped.
#[test]
pub(crate) fn a_live_press_plays_while_paused_or_stopped() {
    for transport in [
        RuntimeTransportState::Playing,
        RuntimeTransportState::Paused,
        RuntimeTransportState::Stopped,
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.transport.transport = transport.clone();

        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));

        assert_eq!(musical_note_ons(&press).len(), 1, "{transport:?}");
    }
}

/// Keys at step quantize plays a press live while stopped or paused, as there is no step to wait
/// for, its tile lit until the release; while playing the press waits for the step.
#[test]
pub(crate) fn a_step_quantized_keys_press_plays_live_only_while_stopped_or_paused() {
    for (transport, live) in [
        (RuntimeTransportState::Playing, false),
        (RuntimeTransportState::Paused, true),
        (RuntimeTransportState::Stopped, true),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            behavior_config: json!({ "quantize": "step" }),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.transport.transport = transport.clone();

        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        assert_eq!(
            musical_note_ons(&press).len(),
            usize::from(live),
            "{transport:?}"
        );
        let lit = |runner: &NativeRunner| match runner.active_engine().state() {
            platform_core::NativeBehaviorState::Keys(state) => {
                state.tiles[platform_core::grid_index(2, 3)]
            }
            state => panic!("{state:?}"),
        };
        assert_eq!(lit(&runner), live, "{transport:?}");
        let _ = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 3 }),
        );
        assert!(!lit(&runner), "{transport:?}");
    }
}

/// A live press skips trigger probability: on a tile painted to zero it still plays, and its
/// press modulates.
#[test]
pub(crate) fn a_live_press_skips_trigger_probability() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    bind_x_to_instrument_volume(&mut runner);
    runner.instruments[0].volume = 10;
    runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Custom;
    runner.layers[0].trigger_probability_map = [TileProbability::Zero; 64];
    runner.refresh_all_layer_links();

    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 3 }));

    assert_eq!(musical_note_ons(&press).len(), 1);
    assert_ne!(runner.instruments[0].volume, 10);
}

/// While Tile On plays no note, with no instrument or another action, a press plays nothing and
/// modulates nothing.
#[test]
pub(crate) fn a_press_is_silent_and_modulates_nothing_while_tile_on_plays_no_note() {
    for (row, value) in [("slot", "none"), ("action", "none"), ("action", "note_off")] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        bind_x_to_instrument_volume(&mut runner);
        runner.instruments[0].volume = 10;
        runner.rebuild_menu();
        let key = format!("layers.0.link.mapping.activate.{row}");
        assert!(runner.menu.set_enum_value_for_key(&key, value));
        runner.apply_or_schedule_menu_key(&key).unwrap();

        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 3 }));
        let release = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 7, "y": 3 }),
        );

        assert!(musical_note_ons(&press).is_empty(), "{row} {value}");
        assert!(words(&release, false).is_empty(), "{row} {value}");
        assert_eq!(runner.instruments[0].volume, 10, "{row} {value}");
    }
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
    runner.refresh_all_layer_links();

    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));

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
    runner.refresh_all_layer_links();

    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 0 }));
    let messages = internal_pulses(&mut runner, 24);

    assert!(musical_note_ons(&messages).is_empty());
}

#[test]
pub(crate) fn scanned_note_on_events_apply_runtime_modulation() {
    let mut runner = scanning_sequencer_runner();
    bind_x_to_instrument_volume(&mut runner);
    runner.instruments[0].volume = 10;
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_all_layer_links();

    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 0 }));
    let messages = internal_pulses(&mut runner, 24);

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
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    let previewed = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert!(previewed
        .iter()
        .any(|message| matches!(message, RunnerMessage::MusicalEvents { .. })));
    runner.layers[0].link.note_preview = false;
    runner.refresh_all_layer_links();

    let messages = device_input(&mut runner, json!({ "type": "grid_press", "x": 4, "y": 3 }));

    assert!(!messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::MusicalEvents { .. })));

    assert!(!runner.held_keys.held(0).is_empty());
    let release = json!({ "type": "grid_release", "x": 2, "y": 3 });
    device_input(&mut runner, release);
    assert!(
        runner.held_keys.held(0).is_empty(),
        "a previewed note ends with its tile, though Note Preview is off by then"
    );
}

#[test]
pub(crate) fn grid_state_edit_emits_deferred_auto_save_when_enabled() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.auto_save_default = true;

    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    let messages = runner.flush_pending_deferred_work_now().unwrap();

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
    runner.transport.layer_clocks[runner.active_layer_index]
        .behavior
        .ticks = 0;
    runner.refresh_all_layer_links();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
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
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));

    runner.select_active_layer(1).unwrap();
    runner.select_active_layer(0).unwrap();

    let model = runner.active_engine().model();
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
    runner.transport.layer_clocks[runner.active_layer_index]
        .behavior
        .ticks = 0;
    runner.refresh_all_layer_links();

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
    runner.transport.layer_clocks[runner.active_layer_index]
        .behavior
        .ticks = 0;
    runner.refresh_all_layer_links();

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
    runner.rebuild_menu();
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
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(number_binding(
        "instruments.0.mixer.volume",
        "Volume",
        0,
        100,
        1,
    ));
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
    runner.refresh_all_layer_links();
    runner
}

/// A Keys tap at step quantize still waiting for its step when a MIDI Start restarts the
/// transport plays on the first step after it, as it would have on its own step, while one still
/// waiting at Stop does not sound at the next Play.
#[test]
fn a_waiting_step_quantized_keys_tap_plays_after_a_start_but_not_after_stop() {
    for stopped in [false, true] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            behavior_config: json!({ "quantize": "step" }),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.test_set_midi_enabled(true);
        runner.transport.transport = RuntimeTransportState::Playing;
        let _ = internal_pulses(&mut runner, 8);
        let mut messages =
            device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        messages.extend(device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 3 }),
        ));
        assert!(
            musical_note_ons(&messages).is_empty(),
            "stopped {stopped}: it waits"
        );
        let mut messages = if stopped {
            runner.send(HostMessage::TransportStop).unwrap();
            device_input(&mut runner, json!({ "type": "button_s", "pressed": true }))
        } else {
            runner.send(HostMessage::MidiRealtimeStart).unwrap()
        };
        assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
        assert_eq!(runner.transport.current_ppqn_pulse, 0, "stopped {stopped}");
        messages.extend(internal_pulses(&mut runner, 24));
        assert_eq!(
            musical_note_ons(&messages).len(),
            usize::from(!stopped),
            "stopped {stopped}"
        );
    }
}
