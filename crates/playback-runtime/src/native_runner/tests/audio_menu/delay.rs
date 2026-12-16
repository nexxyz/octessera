use super::*;
use realtime_engine::synth::FxParamId;

fn set_bus_delay(runner: &mut NativeRunner, mode: &str, time_ms: i32) {
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "timeMode": mode, "timeMs": time_ms, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
}

#[test]
pub(crate) fn delay_time_note_converts_at_current_bpm() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, "note", 250);

    assert_eq!(
        runner
            .menu
            .value_for_key("mixer.buses.0.slot1.delay.timeNote"),
        Some("1/8".into())
    );
    assert!(runner
        .menu
        .focus_item_key("mixer.buses.0.slot1.delay.timeNote"));
    runner.menu.state.editing = true;
    turn_main(&mut runner, 1);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 333);

    turn_main(&mut runner, 5);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 2000);
}

#[test]
pub(crate) fn delay_menu_shows_only_the_time_row_of_its_time_mode() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, "ms", 333);
    let time_ms = "mixer.buses.0.slot1.delay.timeMs";
    let time_note = "mixer.buses.0.slot1.delay.timeNote";

    assert!(runner
        .menu
        .focus_item_key("mixer.buses.0.slot1.delay.timeMode"));
    let labels = |runner: &NativeRunner| {
        runner
            .menu
            .current_siblings()
            .iter()
            .map(|item| item.label.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(&runner),
        [
            "Type",
            "Mix",
            "Spread",
            "Time Mode",
            "Time",
            "Feedback",
            "Defaults"
        ]
    );
    assert_eq!(runner.menu.value_for_key(time_note), None);

    runner.menu.state.editing = true;
    turn_main(&mut runner, 1);
    assert_eq!(runner.menu.current_label(), Some("Time Mode"));
    assert!(runner.menu.state.editing);
    assert_eq!(
        labels(&runner),
        [
            "Type",
            "Mix",
            "Spread",
            "Time Mode",
            "Time Note",
            "Feedback",
            "Defaults"
        ]
    );
    assert_eq!(runner.menu.value_for_key(time_note), Some("1/4T".into()));
    assert_eq!(runner.menu.number_for_key(time_ms), None);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 333);

    turn_main(&mut runner, -1);
    assert_eq!(runner.menu.number_for_key(time_ms), Some(333));
    assert_eq!(runner.menu.value_for_key(time_note), None);
}

#[test]
pub(crate) fn aux_binding_to_the_hidden_time_ms_row_reports_the_synced_time() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, "note", 250);
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("mixer.buses.0.slot1.delay.timeMs".into()),
        press_action: None,
    });

    runner.handle_aux_turn(0, 1).unwrap();

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMode"], "note");
    let toast = runner
        .display
        .toast
        .as_ref()
        .map(|toast| toast.message.clone());
    assert!(
        toast
            .as_deref()
            .is_some_and(|toast| toast == "B1 Dly Tim: 250ms"),
        "{toast:?}"
    );
}

#[test]
pub(crate) fn invalid_delay_fields_are_rejected_on_load() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let payload = config_with(
        &runner,
        json!({ "runtimeConfig": { "mixer": { "buses": [{
            "slot1": { "type": "delay", "delay": { "timeMode": "banana", "timeNote": "bad", "timeMs": 9999, "feedback": 0.35, "mixPct": 35 } }
        }] } } }),
    );
    assert_rejected_without_byte_changes(&mut runner, payload);
}

#[test]
pub(crate) fn selecting_delay_time_note_updates_time_ms_only_and_sets_it_live() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, "note", 250);
    assert!(runner
        .menu
        .focus_item_key("mixer.buses.0.slot1.delay.timeNote"));
    runner.menu.state.editing = true;

    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 333);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMode"], "note");
    assert_eq!(runner.fx_buses[0].slots[0].params["timeNote"], "1/4T");
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetFxBusParam {
                    bus_index: 0,
                    slot_index: 0,
                    param: FxParamId::TimeMs,
                    value,
                    ..
                } if *value == 333.0
            ))
    )));
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(command, RuntimeAudioCommand::SetFxBusSlot { .. }))
    )));
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["delay"]["timeNote"],
        "1/4T"
    );
}

#[test]
pub(crate) fn delay_time_ms_edit_remains_authoritative() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, "ms", 333);
    assert!(runner
        .menu
        .focus_item_key("mixer.buses.0.slot1.delay.timeMs"));
    runner.menu.state.editing = true;
    runner.menu.turn(-10);
    runner.apply_current_menu_edit().unwrap();

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 283);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMode"], "ms");
}

#[test]
pub(crate) fn bpm_edit_retimes_note_mode_delay_but_not_ms_mode() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.transport.bpm = 120.0;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.fx_buses[0].slots[1].fx_type = "delay".into();
    runner.fx_buses[0].slots[1].params = json!({ "timeMode": "ms", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.fx_buses[0].slots[2].fx_type = "delay".into();
    runner.fx_buses[0].slots[2].params = json!({ "timeMode": "note", "timeNote": "1/4", "timeMs": 500, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();

    assert!(runner.menu.focus_item_key("transport.bpm"));
    runner.menu.state.editing = true;
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -60, "id": "main" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 500);
    assert_eq!(runner.fx_buses[0].slots[1].params["timeMs"], 250);
    assert_eq!(runner.fx_buses[0].slots[2].params["timeMs"], 1000);
    assert_eq!(
        runner
            .menu
            .number_for_key("mixer.buses.0.slot2.delay.timeMs"),
        Some(250)
    );
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetFxBusParam {
                    slot_index: 0,
                    param: FxParamId::TimeMs,
                    value,
                    ..
                } if *value == 500.0
            ))
    )));
    assert_eq!(
        runner
            .menu
            .number_for_key("mixer.buses.0.slot3.delay.timeMs"),
        None
    );
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetFxBusParam {
                    slot_index: 2,
                    param: FxParamId::TimeMs,
                    value,
                    ..
                } if *value == 1000.0
            ))
    )));
}

#[test]
pub(crate) fn note_mode_delay_config_load_uses_payload_bpm() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(config_with(&runner, json!({
            "runtimeConfig": {
                "transport": { "bpm": 60 },
                "mixer": {
                    "buses": [{
                        "slot1": { "type": "delay", "delay": { "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 } }
                    }]
                }
            }
        })))
        .unwrap();

    assert_eq!(runner.transport.bpm, 60.0);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 500);
}

#[test]
pub(crate) fn note_mode_delay_config_load_uses_the_slowest_visible_bpm() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(config_with(&runner, json!({
            "runtimeConfig": {
                "transport": { "bpm": 40 },
                "mixer": {
                    "buses": [{
                        "slot1": { "type": "delay", "delay": { "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 } }
                    }]
                }
            }
        })))
        .unwrap();

    assert_eq!(runner.transport.bpm, 40.0);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 750);
}

#[test]
pub(crate) fn sparse_delay_payload_defaults_to_ms_mode_and_audio_strips_timing_metadata() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner
        .apply_config_payload(config_with(
            &runner,
            json!({
                "runtimeConfig": {
                    "mixer": {
                        "buses": [{
                            "slot1": {
                                "type": "delay",
                                "params": {
                                    "timeMs": 250,
                                    "feedback": 0.35,
                                    "mixPct": 35
                                }
                            }
                        }]
                    }
                }
            }),
        ))
        .unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.rebuild_menu();

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMode"], "ms");
    assert_eq!(runner.fx_buses[0].slots[0].params["timeNote"], "1/8");
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["delay"]["timeMode"],
        "ms"
    );

    assert!(runner
        .menu
        .focus_item_key("mixer.buses.0.slot1.delay.feedback"));
    runner.menu.state.editing = true;
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );

    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetFxBusParam {
                    slot_index: 0,
                    param: realtime_engine::synth::FxParamId::Feedback,
                    ..
                }
            ))
    )));
}

#[test]
pub(crate) fn delay_auto_map_puts_the_active_time_row_on_aux_three() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    for (mode, field) in [("ms", "timeMs"), ("note", "timeNote")] {
        set_bus_delay(&mut runner, mode, 250);
        assert!(runner
            .menu
            .focus_item_key("mixer.buses.0.slot1.delay.feedback"));
        let turn = runner.effective_aux_slot(2).turn.expect("Aux 3 turn");
        assert_eq!(turn.key, format!("mixer.buses.0.slot1.delay.{field}"));
    }
}

/// A note-mode Delay brought back from the slot's type memory, by the Type row or a mapped
/// type change, plays its note at the tempo now, not the time it had when it was put away; the
/// mapped change's slot command is built from the stored params.
#[test]
pub(crate) fn a_note_mode_delay_restored_from_type_memory_plays_at_the_tempo_now() {
    use super::super::tempo_modulation::{set_menu_enum, set_menu_number};
    for mapped in [false, true] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.transport.bpm = 120.0;
        runner.fx_buses[0].slots[0].fx_type = "delay".into();
        runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
        runner.rebuild_menu();
        let key = "mixer.buses.0.slot1.type";
        let switch = |runner: &mut NativeRunner, fx_type: &str| {
            if mapped {
                assert!(runner.apply_param_binding_value(
                    key,
                    json!(fx_type),
                    &mut std::collections::BTreeMap::new()
                ));
            } else {
                set_menu_enum(runner, key, fx_type);
            }
        };
        switch(&mut runner, "chorus");
        set_menu_number(&mut runner, "transport.bpm", 100);
        runner.outbox.drain_audio_commands();

        switch(&mut runner, "delay");

        assert_eq!(
            runner.fx_buses[0].slots[0].params["timeMs"], 300,
            "{mapped}"
        );
        if mapped {
            continue;
        }
        let sent =
            runner
                .outbox
                .drain_audio_commands()
                .into_iter()
                .find_map(|command| match command {
                    RuntimeAudioCommand::SetFxBusSlot {
                        fx_type, params, ..
                    } if fx_type == "delay" => params.get("timeMs").cloned(),
                    _ => None,
                });
        assert_eq!(sent, Some(json!(300)));
    }
}
