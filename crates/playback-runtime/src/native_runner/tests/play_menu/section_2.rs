use super::*;

#[test]
pub(crate) fn pan_page_grid_edit_sends_live_mixer_commands() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Pan);

    let direct = device_input(&mut runner, json!({ "type": "grid_press", "x": 6, "y": 0 }));

    assert_eq!(runner.instruments[0].pan_pos, 27);
    assert!(direct.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetInstrumentMixer {
                    instrument_slot: 0,
                    volume_pct: None,
                    pan_pos: Some(27),
                    ..
                }
            ))
    )));

    runner.instruments[0].route = MixerRoute::FxBus(0);
    let bus = device_input(&mut runner, json!({ "type": "grid_press", "x": 1, "y": 0 }));

    assert_eq!(runner.instruments[0].pan_pos, 5);
    assert_eq!(runner.fx_buses[0].pan_pos, 5);
    assert!(bus.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetInstrumentMixer {
                    instrument_slot: 0,
                    volume_pct: None,
                    pan_pos: Some(5),
                    ..
                }
            )) && commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetFxBusMixer {
                    bus_index: 0,
                    pan_pos: Some(5),
                    ..
                }
            ))
    )));
}

#[test]
pub(crate) fn entering_build_or_link_clears_active_play_overlay_but_keeps_selected_page() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.play_mode = PlayMode::Pan;
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Pan);
    runner.rebuild_menu();

    let build_response = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(runner.active_play_mode, ActivePlayMode::None);
    assert_eq!(runner.play_mode, PlayMode::Pan);
    assert_eq!(snapshot_from(&build_response)["display"]["title"], "/Build");

    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Pan);
    runner.menu.state.stack.clear();
    runner.menu.select_label("Link");

    let link_response = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(runner.active_play_mode, ActivePlayMode::None);
    assert_eq!(runner.play_mode, PlayMode::Pan);
    assert_eq!(snapshot_from(&link_response)["display"]["title"], "/Link");
}

#[test]
pub(crate) fn trigger_gate_page_edits_only_selected_layer_row() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::TriggerGate);

    let changed = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 1 }));

    assert_eq!(
        runner.layers[0].link.trigger_probability_mode,
        TriggerProbabilityMode::Full
    );
    assert_eq!(
        runner.layers[1].link.trigger_probability_mode,
        TriggerProbabilityMode::Zero
    );
    let changed_snapshot = snapshot_from(&changed);
    let tiles = led_tiles(&changed_snapshot);
    let row1_zero = tiles[display_index(0, 1)].as_object().unwrap();
    assert!(row1_zero["r"].as_i64().unwrap() > 0);
    assert!(row1_zero["r"].as_i64().unwrap() >= row1_zero["g"].as_i64().unwrap());
}

#[test]
pub(crate) fn trigger_gate_all_layers_button_edits_all_rows() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::TriggerGate);

    let _ = device_input(&mut runner, json!({ "type": "grid_press", "x": 6, "y": 0 }));

    assert!(runner
        .layers
        .iter()
        .map(|layer| &layer.link.trigger_probability_mode)
        .all(|mode| *mode == TriggerProbabilityMode::Custom));
}

#[test]
pub(crate) fn trigger_gate_presses_toast_and_none_layers_are_dark_and_ignored() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::TriggerGate);
    let empty = 5;
    runner.layers[empty].behavior_id = "none".into();
    runner
        .replace_layer_engine_with_config(empty, NativeBehavior::None, Value::Null, None)
        .unwrap();
    let toast = |runner: &NativeRunner| runner.display.toast.as_ref().unwrap().message.clone();

    let _ = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    assert_eq!(toast(&runner), "L1 triggers 0%");
    let before = runner.layers[empty].link.trigger_probability_mode;
    let _ = device_input(
        &mut runner,
        json!({ "type": "grid_press", "x": 1, "y": empty }),
    );
    assert_eq!(runner.layers[empty].link.trigger_probability_mode, before);
    assert_eq!(toast(&runner), "L1 triggers 0%");
    let tiles = led_tiles(&runner.snapshot().unwrap());
    for x in 0..3 {
        assert_eq!(
            tiles[display_index(x, empty)],
            led_rgb(platform_core::palette::BLACK)
        );
    }
    let _ = device_input(&mut runner, json!({ "type": "grid_press", "x": 6, "y": 0 }));
    assert_eq!(toast(&runner), "All triggers custom");
}

#[test]
pub(crate) fn combined_modifier_left_column_ignores_a_none_layer_like_the_trigger_gate_page() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[5].behavior_id = "none".into();
    runner
        .replace_layer_engine_with_config(5, NativeBehavior::None, Value::Null, None)
        .unwrap();
    let before = runner.layers[5].link.trigger_probability_mode;
    runner.display.toast = None;
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_combined_modifier", "pressed": true }),
    );
    let _ = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 5 }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_combined_modifier", "pressed": false }),
    );
    assert_eq!(runner.layers[5].link.trigger_probability_mode, before);
    assert!(runner
        .display
        .toast
        .as_ref()
        .is_none_or(|toast| !toast.message.contains("triggers")));
}

#[test]
pub(crate) fn combined_modifier_left_column_toggles_layer_trigger_mode_to_zero_and_restores_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Custom;

    let _ = device_input(
        &mut runner,
        json!({ "type": "button_combined_modifier", "pressed": true }),
    );
    let _ = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    assert_eq!(
        runner.layers[0].link.trigger_probability_mode,
        TriggerProbabilityMode::Zero
    );
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["layers"][0]["link"]["triggerProbabilityMode"],
        "zero"
    );

    let _ = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    assert_eq!(
        runner.layers[0].link.trigger_probability_mode,
        TriggerProbabilityMode::Custom
    );

    let _ = device_input(
        &mut runner,
        json!({ "type": "button_combined_modifier", "pressed": false }),
    );
}

#[test]
pub(crate) fn combined_modifier_left_column_toggles_selected_layer_trigger_mode() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_layer_index = 2;
    runner.layers[2].link.trigger_probability_mode = TriggerProbabilityMode::Custom;

    let _ = device_input(
        &mut runner,
        json!({ "type": "button_combined_modifier", "pressed": true }),
    );
    let _ = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 2 }));

    assert_eq!(
        runner.layers[0].link.trigger_probability_mode,
        TriggerProbabilityMode::Full
    );
    assert_eq!(
        runner.layers[2].link.trigger_probability_mode,
        TriggerProbabilityMode::Zero
    );
    assert_eq!(
        runner.layers[0].link.trigger_probability_mode,
        TriggerProbabilityMode::Full
    );
    assert_eq!(
        runner.layers[2].link.trigger_probability_mode,
        TriggerProbabilityMode::Zero
    );
}

#[test]
pub(crate) fn fn_rightmost_grid_column_selects_technical_play_pages() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));

    let mix = press_grid(&mut runner, 7, 0);
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Mix));
    assert_eq!(snapshot_from(&mix)["display"]["title"], "/Play");
    assert_eq!(runner.menu.current_key(), Some("play.page.mix"));

    let _ = press_grid(&mut runner, 7, 1);
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Pan));
    assert_eq!(runner.menu.current_key(), Some("play.page.pan"));

    let _ = press_grid(&mut runner, 7, 2);
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Route)
    );
    assert_eq!(runner.menu.current_key(), Some("play.page.route"));

    let _ = press_grid(&mut runner, 7, 3);
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Tempo)
    );
    assert_eq!(runner.menu.current_key(), Some("play.page.tempo"));

    let _ = press_grid(&mut runner, 7, 4);
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Lfo));
    assert_eq!(runner.menu.current_key(), Some("play.page.lfo"));

    let _ = press_grid(&mut runner, 7, 5);
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Faders)
    );
    assert_eq!(runner.menu.current_key(), Some("play.page.faders"));

    for free_row in [6, 7] {
        let _ = press_grid(&mut runner, 7, free_row);
        assert_eq!(
            runner.active_play_mode,
            ActivePlayMode::Page(PlayMode::Faders),
            "row {free_row}"
        );
    }
}

#[test]
pub(crate) fn shift_fn_rightmost_grid_column_selects_musical_play_pages() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for button in ["button_shift", "button_fn"] {
        let _ = device_input(&mut runner, json!({ "type": button, "pressed": true }));
    }
    assert!(runner.display.ui.combined_modifier_held);

    for (row, mode, toast) in [
        (0, "fx", "FX"),
        (1, "xy", "XY"),
        (2, "transpose", "Transpose"),
        (3, "rate", "Rate"),
        (4, "trigger-gate", "Trigger Gate"),
    ] {
        let messages = press_grid(&mut runner, 7, row);
        assert_eq!(runner.active_play_mode.wire_name(), mode);
        let _ = messages;
        assert_eq!(runner.display.toast.as_ref().unwrap().message, toast);
        assert_eq!(
            runner.menu.current_key(),
            Some(format!("play.page.{mode}").as_str())
        );
    }
    for free_row in [5, 6, 7] {
        let _ = press_grid(&mut runner, 7, free_row);
        assert_eq!(
            runner.active_play_mode,
            ActivePlayMode::Page(PlayMode::TriggerGate),
            "row {free_row}"
        );
    }
}

fn press_grid(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }))
}

#[test]
pub(crate) fn play_transpose_layer_selection_controls_routing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    runner.transpose.offsets[0] = 7;
    assert_eq!(runner.play_transpose_offset_for_layer(0), 7);

    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));

    assert!(!runner.transpose.enabled[0]);
    assert_eq!(runner.play_transpose_offset_for_layer(0), 0);
}

#[test]
pub(crate) fn fn_leftmost_grid_column_switches_active_layer() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_layer_behavior_selection(2, "sequencer")
        .unwrap();

    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let messages = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 2 }));

    assert_eq!(runner.active_layer_index, 2);
    assert_eq!(runner.active_behavior().id(), "sequencer");
    assert_eq!(snapshot_from(&messages)["activeBehavior"], "sequencer");
}

#[test]
pub(crate) fn play_trigger_gate_leds_show_layer_modes_and_all_layers_actions() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::TriggerGate);
    runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Custom;
    runner.layers[1].link.trigger_probability_mode = TriggerProbabilityMode::Full;

    let snapshot = runner.snapshot().unwrap();
    let tiles = led_tiles(&snapshot);
    let part0_zero = tiles[display_index(0, 0)].as_object().unwrap();
    let part0_custom = tiles[display_index(1, 0)].as_object().unwrap();
    let part1_full = tiles[display_index(2, 1)].as_object().unwrap();
    let all_custom = tiles[display_index(6, 0)].as_object().unwrap();

    assert!(part0_custom["r"].as_i64().unwrap() > 100 && part0_custom["g"].as_i64().unwrap() > 80);
    assert!(
        part0_zero["r"].as_i64().unwrap() > 0
            && part0_zero["r"].as_i64().unwrap() >= part0_zero["g"].as_i64().unwrap()
    );
    assert!(part1_full["g"].as_i64().unwrap() > part1_full["r"].as_i64().unwrap());
    assert!(all_custom["r"].as_i64().unwrap() > 100 && all_custom["g"].as_i64().unwrap() > 80);
}

#[test]
pub(crate) fn back_exits_active_play_overlay_and_menu_context() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Fx);
    runner.menu.open_labels(&["Play"]);
    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    assert_eq!(runner.active_play_mode, ActivePlayMode::None);
    assert!(runner.menu.state.stack.is_empty());
}
