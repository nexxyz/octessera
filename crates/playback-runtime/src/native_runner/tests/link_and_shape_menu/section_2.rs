use super::*;

#[test]
pub(crate) fn snapshot_exposes_platform_sized_instrument_slots() {
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let snapshot = runner.snapshot().unwrap();
    let instruments = snapshot["settings"]["instruments"].as_array().unwrap();

    assert_eq!(instruments.len(), INSTRUMENT_COUNT);
    assert!(instruments
        .iter()
        .all(|instrument| instrument["type"] == "synth"));
}

#[test]
pub(crate) fn voice_menu_visibility_follows_instrument_type() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].name = "sampler".into();
    runner.rebuild_menu();

    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_turn", "delta": 2, "id": "main" }),
        request_snapshot: None,
    });
    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_press", "id": "main" }),
        request_snapshot: None,
    });
    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_press", "id": "main" }),
        request_snapshot: None,
    });
    let sampler = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let sampler_lines = snapshot_from(&sampler)["display"]["lines"]
        .as_array()
        .unwrap()
        .clone();
    assert!(sampler_lines
        .iter()
        .any(|line| line.as_str().unwrap_or("").trim() == "Sampler >"));
    assert!(!sampler_lines
        .iter()
        .any(|line| line.as_str().unwrap_or("").trim() == "Synth >"));

    runner.instruments[0].kind = InstrumentType::Midi;
    runner.instruments[0].name = "midi".into();
    runner.rebuild_menu();
    let midi = runner.snapshot().unwrap();
    let midi_lines = midi["display"]["lines"].as_array().unwrap();
    assert!(midi_lines
        .iter()
        .any(|line| line.as_str().unwrap_or("").trim() == "MIDI Inst. >"));
    assert!(!midi_lines
        .iter()
        .any(|line| line.as_str().unwrap_or("").trim() == "Mixer >"));
}

#[test]
pub(crate) fn midi_instrument_params_edit_through_menu() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Midi;
    runner.instruments[0].name = "midi".into();
    runner.rebuild_menu();
    runner
        .menu
        .open_labels(&["Shape", "I1: MIDI Inst. ch1", "MIDI Inst."]);
    runner.menu.select_label("Channel");

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 4, "id": "main" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );

    runner.menu.select_label("Velocity");

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -10, "id": "main" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::Snapshot { .. })));
    let snapshot = runner.snapshot().unwrap();

    assert_eq!(snapshot["settings"]["instruments"][0]["midi"]["channel"], 5);
    assert_eq!(
        snapshot["settings"]["instruments"][0]["midi"]["velocity"],
        90
    );
}

#[test]
pub(crate) fn instrument_clone_and_reset_actions_update_slots() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].name = "kit".into();
    runner.instruments[0].auto_name = false;
    runner.instruments[1] = NativeInstrumentSlot::reset(1);

    runner
        .execute_menu_action(NativeMenuAction::CloneInstrument { index: 0 })
        .unwrap();
    assert_eq!(
        runner.display.confirm_dialog.as_ref().unwrap().title,
        "Confirm Clone"
    );
    confirm_current_dialog(&mut runner);

    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Cloned to I2"
    );
    assert_eq!(runner.instruments[1].kind, InstrumentType::Sampler);
    assert_eq!(runner.instruments[1].name, "Sampler");
    assert!(runner.instruments[1].auto_name);
    assert!(!runner.instruments[1].midi_enabled);
    assert_eq!(runner.instruments[1].midi_channel, 2);
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["instruments"][1]["type"],
        "sampler"
    );

    runner
        .execute_menu_action(NativeMenuAction::ResetInstrument { index: 1 })
        .unwrap();
    assert_eq!(
        runner.display.confirm_dialog.as_ref().unwrap().title,
        "Confirm Reset"
    );
    confirm_current_dialog(&mut runner);

    assert_eq!(runner.display.toast.as_ref().unwrap().message, "Reset I2");
    assert_eq!(runner.instruments[1].kind, InstrumentType::None);
    assert_eq!(runner.instruments[1].name, "None");
    assert_eq!(runner.instruments[1].midi_channel, 2);
}

#[test]
pub(crate) fn every_slot_starts_and_clones_onto_its_own_midi_channel() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let payload = runner.config_payload();
    for slot in 0..8 {
        assert_eq!(runner.instruments[slot].midi_channel, slot as u8 + 1);
        assert_eq!(
            payload["runtimeConfig"]["instruments"][slot]["midi"]["channel"],
            slot + 1
        );
    }
    runner.instruments[0].kind = InstrumentType::MidiDrum;
    runner.instruments[0].midi_drum.settings.channel = 10;
    runner.instruments[6] = NativeInstrumentSlot::reset(6);
    runner
        .execute_menu_action(NativeMenuAction::CloneInstrument { index: 0 })
        .unwrap();
    confirm_current_dialog(&mut runner);
    let clone = &runner.instruments[6];
    assert_eq!(clone.kind, InstrumentType::MidiDrum);
    assert_eq!(
        (clone.midi_channel, clone.midi_drum.settings.channel),
        (7, 10),
        "MIDI Inst. on the slot number, MIDI Drum on GM channel 10"
    );
    for slot in [NativeInstrumentSlot::new(4), NativeInstrumentSlot::reset(4)] {
        assert_eq!(slot.midi_drum.settings.channel, 10);
    }
    assert!(!clone.midi_drum.settings.enabled);
}
