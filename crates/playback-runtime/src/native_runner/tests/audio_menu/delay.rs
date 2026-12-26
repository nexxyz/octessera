use super::*;
use realtime_engine::synth::FxParamId;

fn set_bus_delay(runner: &mut NativeRunner, mode: i32, time_ms: i32) {
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "timeMode": mode, "timeMs": time_ms, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
}

/// The Time Note row steps through note values, shown by name, and stores the note's index; the
/// delay's Time in ms stays where it was.
#[test]
pub(crate) fn delay_time_note_steps_through_note_values() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, 1, 250);
    let key = "mixer.buses.0.slot1.delay.timeNote";

    let shown = |runner: &NativeRunner| {
        let index = runner.menu.number_for_key(key).expect("a Time Note row");
        crate::native_menu::format_values::format_display_value(Some(key), index)
    };
    assert_eq!(shown(&runner), "1/8");
    assert!(runner.menu.focus_item_key(key));
    runner.menu.state.editing = true;
    turn_main(&mut runner, 1);
    assert_eq!(shown(&runner), "1/4T");
    assert_eq!(runner.fx_buses[0].slots[0].params["timeNote"], 6);

    turn_main(&mut runner, 5);
    assert_eq!(shown(&runner), "1/1");
    assert_eq!(runner.fx_buses[0].slots[0].params["timeNote"], 11);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
}

#[test]
pub(crate) fn delay_menu_shows_only_the_time_row_of_its_time_mode() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, 0, 333);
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
            "Load Defaults"
        ]
    );
    assert_eq!(runner.menu.number_for_key(time_note), None);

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
            "Load Defaults"
        ]
    );
    assert_eq!(runner.menu.number_for_key(time_note), Some(5));
    assert_eq!(runner.menu.number_for_key(time_ms), None);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 333);

    turn_main(&mut runner, -1);
    assert_eq!(runner.menu.number_for_key(time_ms), Some(250));
    assert_eq!(runner.menu.number_for_key(time_note), None);
}

#[test]
pub(crate) fn aux_binding_to_the_hidden_time_ms_row_reports_the_stored_time() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, 1, 250);
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("mixer.buses.0.slot1.delay.timeMs".into()),
        press_action: None,
    });

    runner.handle_aux_turn(0, 1).unwrap();

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMode"], 1);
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

/// Choosing a note sends the delay the note's clock pulses live, without rebuilding the slot, and
/// leaves its Time in ms alone; the engine plays the note at the clock's tempo.
#[test]
pub(crate) fn selecting_delay_time_note_sends_its_pulses_live() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, 1, 250);
    assert!(runner
        .menu
        .focus_item_key("mixer.buses.0.slot1.delay.timeNote"));
    runner.menu.state.editing = true;

    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMode"], 1);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeNote"], 6);
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetFxBusParam {
                    bus_index: 0,
                    slot_index: 0,
                    param: FxParamId::TimePulses,
                    value,
                    ..
                } if *value == 16.0
            ))
    )));
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(command, RuntimeAudioCommand::SetFxBusSlot { .. }))
    )));
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["delay"]["timeNote"],
        6
    );
}

#[test]
pub(crate) fn delay_time_ms_edit_remains_authoritative() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 120.0;
    set_bus_delay(&mut runner, 0, 333);
    assert!(runner
        .menu
        .focus_item_key("mixer.buses.0.slot1.delay.timeMs"));
    runner.menu.state.editing = true;
    runner.menu.turn(-10);
    runner.apply_current_menu_edit().unwrap();

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 283);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMode"], 0);
}

/// A BPM edit leaves every bus Delay's saved Time alone and sends no Time: a note Delay follows
/// the engine tempo clock, which the edit retimes.
#[test]
pub(crate) fn bpm_edit_retimes_the_tempo_clock_and_leaves_delay_times_alone() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.transport.bpm = 120.0;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "timeMode": 1, "timeNote": 5, "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.fx_buses[0].slots[1].fx_type = "delay".into();
    runner.fx_buses[0].slots[1].params =
        json!({ "timeMode": 0, "timeNote": 5, "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
    runner.pending.tempo_anchor = None;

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

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
    assert_eq!(runner.fx_buses[0].slots[1].params["timeMs"], 250);
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetFxBusParam { param: FxParamId::TimeMs, .. }
            ))
    )));
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::TempoAnchor {
            anchor: crate::protocol::TempoAnchor::Tempo { bpm }
        } if *bpm == 60.0
    )));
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

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMode"], 0);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeNote"], 5);
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["delay"]["timeMode"],
        0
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
    for (mode, field) in [(0, "timeMs"), (1, "timeNote")] {
        set_bus_delay(&mut runner, mode, 250);
        assert!(runner
            .menu
            .focus_item_key("mixer.buses.0.slot1.delay.feedback"));
        let turn = runner.effective_aux_slot(2).turn.expect("Aux 3 turn");
        assert_eq!(turn.key, format!("mixer.buses.0.slot1.delay.{field}"));
    }
}

/// A note-mode Delay brought back from the slot's type memory, by the Type row or a mapped type
/// change, comes back with its note; the slot command carries the note as clock pulses, so it
/// plays at the tempo now.
#[test]
pub(crate) fn a_note_mode_delay_restored_from_type_memory_plays_its_note() {
    use super::super::tempo_modulation::{set_menu_enum, set_menu_number};
    for mapped in [false, true] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.transport.bpm = 120.0;
        runner.fx_buses[0].slots[0].fx_type = "delay".into();
        runner.fx_buses[0].slots[0].params =
            json!({ "timeMode": 1, "timeNote": 5, "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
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
            runner.fx_buses[0].slots[0].params["timeNote"], 5,
            "{mapped}"
        );
        if mapped {
            continue;
        }
        let sent = runner
            .outbox
            .drain_audio_commands()
            .into_iter()
            .find_map(|command| match command {
                RuntimeAudioCommand::SetFxBusSlot {
                    fx_type, params, ..
                } if fx_type == "delay" => Some(params),
                _ => None,
            })
            .expect("a delay slot command");
        assert_eq!(sent.get("timePulses"), Some(&json!(12)));
        assert_eq!(sent.get("timeMode"), Some(&json!(1)));
        assert_eq!(sent.get("timeNote"), None);
    }
}
