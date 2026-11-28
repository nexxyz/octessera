use super::*;
use crate::oled_frame::TOAST_RECT;

#[test]
pub(crate) fn snapshot_settings_include_complete_audio_config_shapes() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].sample_base_velocity = 72;
    runner.instruments[0].sample_amp_env = json!({ "attackMs": 11 });
    runner.instruments[0].sample_filter = json!({ "type": "highpass", "cutoffHz": 1200 });
    runner.instruments[0].sample_filter_env = json!({ "releaseMs": 222 });
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMs": 333, "feedback": 0.42, "mixPct": 44 });
    runner.global_fx_slots[0] = "distortion".into();
    runner.global_fx_params[0] = json!({ "drive": 3.5, "clip": 0.75, "mixPct": 88 });

    let snapshot = runner.snapshot().unwrap();

    assert_eq!(
        snapshot["settings"]["instruments"][0]["sample"]["baseVelocity"],
        72
    );
    assert_eq!(
        snapshot["settings"]["instruments"][0]["sample"]["ampEnv"]["attackMs"],
        11
    );
    assert_eq!(
        snapshot["settings"]["instruments"][0]["sample"]["filter"]["type"],
        "highpass"
    );
    assert_eq!(
        snapshot["settings"]["instruments"][0]["sample"]["filterEnv"]["releaseMs"],
        222
    );
    assert_eq!(
        snapshot["settings"]["mixer"]["buses"][0]["slot1"]["params"]["feedback"],
        0.42
    );
    assert_eq!(
        snapshot["settings"]["mixer"]["master"]["slots"][0]["params"]["clip"],
        0.75
    );
}

#[test]
pub(crate) fn first_snapshot_emits_full_audio_config_command() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.display.ui.master_volume = 64;

    let messages = runner.messages_with_snapshot().unwrap();

    let command = messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => commands.iter().find_map(|command| {
                if let RuntimeAudioCommand::SetAudioConfig {
                    revision, config, ..
                } = command
                {
                    Some((*revision, config))
                } else {
                    None
                }
            }),
            _ => None,
        })
        .expect("full audio config command");
    assert_eq!(command.0, runner.audio_revisions.revision);
    assert_eq!(command.1["masterVolume"], 64);
    assert_eq!(command.1["voiceStealingMode"], "auto-balanced");
    assert!(command.1["instruments"].is_array());
}

#[test]
pub(crate) fn device_input_json_defaults_to_snapshot_response() {
    let message: HostMessage = serde_json::from_value(json!({
        "type": "device_input",
        "input": { "type": "button_s", "pressed": true }
    }))
    .unwrap();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    let messages = runner.send(message).unwrap();

    assert!(messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::Snapshot { .. })));
}

#[test]
pub(crate) fn device_input_can_skip_snapshot_response() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    let messages = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "button_s", "pressed": true }),
            request_snapshot: Some(false),
        })
        .unwrap();

    assert!(!messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::Snapshot { .. })));
    assert!(messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::RuntimeStatus { .. })));
    assert!(messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::AudioCommands { .. })));
}

#[test]
pub(crate) fn voice_stealing_mode_change_emits_full_audio_config_command() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["sound"]["voiceStealingMode"] = json!("auto-hard");

    runner.apply_config_payload(payload).unwrap();
    let messages = runner.messages_with_snapshot().unwrap();

    let config = messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => commands.iter().find_map(|command| {
                if let RuntimeAudioCommand::SetAudioConfig { config, .. } = command {
                    Some(config)
                } else {
                    None
                }
            }),
            _ => None,
        })
        .expect("full audio config command");
    assert_eq!(config["voiceStealingMode"], "auto-hard");
}

#[test]
pub(crate) fn runtime_snapshot_serializes_menu_scroll_metadata() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.menu.press();
    runner.menu.select_label("L8: life");

    let snapshot = runner.snapshot().unwrap();

    assert_eq!(snapshot["display"]["scrollOffset"], 1);
    assert_eq!(snapshot["display"]["totalRows"], 9);
    assert_eq!(snapshot["display"]["visibleRows"], 8);
}

#[test]
pub(crate) fn selected_short_menu_row_stays_stable_while_highlighted() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("inputEventsWhilePaused"));

    runner.display.menu_scroll_offset = 0;
    let initial = runner.snapshot().unwrap();
    assert_eq!(initial["display"]["lines"][3], "  Paused Events On");

    runner.display.menu_scroll_offset = 3;
    let still_waiting = runner.snapshot().unwrap();
    assert_eq!(still_waiting["display"]["lines"][3], "  Paused Events On");

    runner.display.menu_scroll_offset = 4;
    let scrolled = runner.snapshot().unwrap();
    assert_eq!(scrolled["display"]["lines"][3], "  Paused Events On");

    runner.display.menu_scroll_offset = 27;
    let end_hold = runner.snapshot().unwrap();
    assert_eq!(end_hold["display"]["lines"][3], "  Paused Events On");

    runner.display.menu_scroll_offset = 99;
    let later = runner.snapshot().unwrap();
    assert_eq!(later["display"]["lines"][3], "  Paused Events On");

    runner.display.menu_scroll_offset = 4;
    runner.menu.state.editing = true;
    let editing = runner.snapshot().unwrap();
    assert_eq!(editing["display"]["lines"][3], "  Paused Events On");
}

#[test]
pub(crate) fn selected_group_row_scrolls_full_link_target_label() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].param_mods.x[0] = Some(NativeParamBinding {
        key: "instruments.0.sample.filter.resonance".into(),
        label: Some("Filter Resonance Amount".into()),
        kind: "number".into(),
        min: Some(0.0),
        max: Some(100.0),
        step: Some(1.0),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    });
    runner.menu.rebuild(runner.menu_config());
    assert!(runner.menu.focus_item_key("param:0:x:0"));

    runner.display.menu_scroll_offset = 0;
    let initial = runner.snapshot().unwrap();
    let selected_row = initial["selectedRow"].as_u64().unwrap() as usize;
    let initial_line = initial["display"]["lines"][selected_row].as_str().unwrap();
    assert!(!initial_line.contains("Amount"));

    runner.display.menu_scroll_offset = 36;
    let scrolled = runner.snapshot().unwrap();
    let scrolled_line = scrolled["display"]["lines"][selected_row].as_str().unwrap();
    assert!(
        scrolled_line.contains("Amount >"),
        "scrolled line was {scrolled_line:?}"
    );
}

#[test]
pub(crate) fn menu_navigation_resets_selected_row_scroll() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.display.menu_scroll_offset = 12;
    let _ = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
            request_snapshot: None,
        })
        .unwrap();
    assert_eq!(runner.display.menu_scroll_offset, 1);
}

#[test]
pub(crate) fn unbound_aux_inputs_show_toast_without_navigating_menu() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.aux_auto_map_enabled = false;
    let original_stack = runner.menu.state.stack.clone();
    let original_cursor = runner.menu.state.cursor;

    let _ = runner
        .send(HostMessage::DeviceInput {
            input: json!({ "type": "encoder_turn", "delta": 1, "id": "aux1" }),
            request_snapshot: None,
        })
        .unwrap();
    let snapshot = runner.snapshot().unwrap();

    assert_eq!(runner.menu.state.stack, original_stack);
    assert_eq!(runner.menu.state.cursor, original_cursor);
    assert_eq!(snapshot["display"]["toast"], "Trn-1: No binding");
}

#[test]
pub(crate) fn toasts_expire_after_timeout() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.display.oled_mode = NativeOledMode::Normal;
    runner.display.oled_splash_text.clear();
    runner.display.oled_splash_until = None;
    runner.set_toast_for_test("Temporary toast");

    assert_eq!(
        runner.snapshot().unwrap()["display"]["toast"],
        "Temporary toast"
    );

    runner.age_toast_state_for_test(2500);
    let _ = runner.messages_with_snapshot().unwrap();

    assert_eq!(runner.snapshot().unwrap()["display"]["toast"], "");
}

#[test]
pub(crate) fn repeated_aux_turns_keep_the_toast_at_its_end_and_update_the_value() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.open_labels(&[
        "Shape",
        "Instruments",
        "I1: Synth direct",
        "Synth",
        "Filter",
    ]);
    runner.menu.select_label("Cutoff");
    let turn = |runner: &mut NativeRunner| {
        let messages = runner
            .send(HostMessage::DeviceInput {
                input: json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
                request_snapshot: None,
            })
            .unwrap();
        snapshot_from(&messages)["display"]["toast"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    let current_value = |runner: &NativeRunner| {
        let message = &runner.display.toast.as_ref().unwrap().message;
        message.rsplit(": ").next().unwrap().to_string()
    };

    let first = turn(&mut runner);
    assert_eq!(first.chars().count(), TOAST_RECT.columns());
    assert!(first.ends_with(&current_value(&runner)), "{first}");
    assert!(runner
        .display
        .toast
        .as_ref()
        .unwrap()
        .message
        .starts_with("Trn-1: "));
    let message_length = runner
        .display
        .toast
        .as_ref()
        .unwrap()
        .message
        .chars()
        .count();
    assert!(message_length > TOAST_RECT.columns());
    let _ = runner.messages_with_snapshot().unwrap();
    let held = runner.snapshot().unwrap()["display"]["toast"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(held.ends_with(&current_value(&runner)), "{held}");

    let second = turn(&mut runner);
    let value = current_value(&runner);
    assert!(second.ends_with(&value), "{second}");
    assert!(second.contains("Cutoff: "), "{second}");
    let third = turn(&mut runner);
    assert_ne!(current_value(&runner), value);
    assert!(third.ends_with(&current_value(&runner)), "{third}");

    runner.age_toast_state_for_test(2500);
    let _ = runner.messages_with_snapshot().unwrap();
    assert_eq!(runner.snapshot().unwrap()["display"]["toast"], "");
    let fresh = turn(&mut runner);
    assert!(fresh.ends_with(&current_value(&runner)), "{fresh}");
}

#[test]
pub(crate) fn scanning_sequencer_pattern_emits_different_rows_over_scan_steps() {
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
    runner.layers[0].link.activate_slot = 1;
    runner.layers[0].link.stable_slot = 1;
    scan_every_lit_step(&mut runner.layers[0].link);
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

    let first_notes = musical_note_ons(&first);
    let second_notes = musical_note_ons(&second);
    assert!(first_notes.iter().any(|(channel, _)| *channel == 1));
    assert!(second_notes.iter().any(|(channel, _)| *channel == 1));
    assert_ne!(first_notes, second_notes);
}
