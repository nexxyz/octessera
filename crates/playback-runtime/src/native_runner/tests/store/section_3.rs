use super::*;
use crate::native_menu::PlatformAction;

#[test]
pub(crate) fn patch_load_brings_its_own_aux_layout() {
    let mut source = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    source.aux_bindings[1] = Some(NativeAuxBinding {
        turn_key: Some("layers.0.link.triggerProbabilityHighPct".into()),
        press_action: Some(NativeMenuAction::PlatformEffect(PlatformAction::PlayFxMap)),
    });
    source.shift_aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("transport.bpm".into()),
        press_action: None,
    });
    let patch = source.patch_payload().unwrap();
    assert!(source.device_config_payload().unwrap()["runtimeConfig"]
        .get("auxBindings")
        .is_none());

    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.aux_bindings[2] = Some(NativeAuxBinding {
        turn_key: Some("instruments.0.mixer.volume".into()),
        press_action: None,
    });
    loaded.apply_patch_payload_preserving_device(patch).unwrap();

    assert_eq!(loaded.aux_bindings, source.aux_bindings);
    assert_eq!(loaded.shift_aux_bindings, source.shift_aux_bindings);
}

/// Mappings are for performance: a patch saved with a mapping on a System setting or action
/// still loads, with that mapping gone and every other one kept.
#[test]
pub(crate) fn patch_load_drops_mappings_on_system_settings_and_actions() {
    let source = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut patch = source.patch_payload().unwrap();
    let reboot = json!({ "kind": "platform_effect", "action": "system.reboot" });
    let system_binding = |key: &str| json!({ "key": key, "label": key, "kind": "number", "min": 0, "max": 100, "invert": false });
    let runtime = &mut patch["runtimeConfig"];
    runtime["auxBindings"]["aux1"] = json!({ "turnKey": "masterVolume", "pressAction": reboot });
    runtime["auxBindings"]["aux2"] = json!({
        "turnKey": "transport.bpm",
        "pressAction": { "kind": "platform_effect", "action": "midi.panic" }
    });
    runtime["shiftAuxBindings"]["aux1"] = json!({ "turnKey": "displayBrightness", "pressAction": { "kind": "reset_behavior", "layer": 0 } });
    runtime["faders"]["actionCols"] = json!(1);
    runtime["faders"]["tiles"] = json!([
        {
            "x": 7, "y": 0, "type": "action", "target": null,
            "action": { "kind": "reset_behavior", "layer": 0 }, "shiftAction": reboot
        },
        {
            "x": 7, "y": 1, "type": "param", "target": "gridBrightness",
            "action": null, "shiftAction": null
        }
    ]);
    runtime["faders"]["sliders"][0]["target"] = json!({
        "key": "instruments.0.velocityScalePct",
        "label": "Vel Scale",
        "kind": "number",
        "min": 0,
        "max": 200,
        "invert": false
    });
    runtime["faders"]["sliders"][0]["shiftTarget"] = system_binding("masterVolume");
    runtime["midiCcMappings"][0]["target"] = system_binding("displayBrightness");
    runtime["linkLfos"][0]["target"] = system_binding("gridBrightness");
    runtime["linkLfos"][1]["target"] = json!({
        "key": "instruments.0.mixer.volume",
        "label": "Volume",
        "kind": "number",
        "min": 0,
        "max": 100,
        "invert": false
    });
    runtime["xy"]["x"] = json!({
        "key": "sound.voiceStealingMode",
        "label": "Polyphony",
        "kind": "enum",
        "options": ["fixed12", "fixed16"],
        "invert": false
    });
    runtime["layers"][0]["paramMods"]["y"][1] = system_binding("sound.optimizeFor");
    runtime["xy"]["y"] = json!({
        "key": "instruments.0.mixer.volume",
        "label": "Volume",
        "kind": "number",
        "min": 0,
        "max": 100,
        "invert": false
    });

    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_patch_payload_preserving_device(patch).unwrap();

    assert_eq!(loaded.aux_bindings[0], None);
    assert_eq!(
        loaded.aux_bindings[1],
        Some(NativeAuxBinding {
            turn_key: Some("transport.bpm".into()),
            press_action: None,
        })
    );
    assert_eq!(
        loaded.shift_aux_bindings[0],
        Some(NativeAuxBinding {
            turn_key: None,
            press_action: Some(NativeMenuAction::RestartLayer { layer_index: 0 }),
        })
    );
    let tiles = &loaded.faders.tiles;
    assert_eq!(tiles[0].mapping.actions[1], None);
    assert!(tiles[0].mapping.actions[0].is_some());
    assert_eq!(tiles[1].mapping.target, None);
    assert!(loaded.faders.sliders[0][0].is_some());
    assert_eq!(loaded.faders.sliders[0][1], None);
    assert_eq!(loaded.midi_cc_mappings[0].target, None);
    assert_eq!(loaded.xy.x_binding, None);
    assert!(loaded.xy.y_binding.is_some());
    assert_eq!(
        loaded.layers[0].param_mods.slots(ModulationAxis::Y)[1],
        None
    );
    assert_eq!(loaded.link_lfos[0].target, None);
    assert_eq!(
        loaded.link_lfos[1]
            .target
            .as_ref()
            .map(|target| target.key.as_str()),
        Some("instruments.0.mixer.volume")
    );
}

#[test]
pub(crate) fn device_config_apply_keeps_the_patch_aux_layout() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let system = split_system_patch_documents(&runner.config_payload())
        .unwrap()
        .system;
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("instruments.0.mixer.volume".into()),
        press_action: None,
    });
    runner.shift_aux_bindings[1] = Some(NativeAuxBinding {
        turn_key: Some("transport.bpm".into()),
        press_action: None,
    });
    let bindings = (
        runner.aux_bindings.clone(),
        runner.shift_aux_bindings.clone(),
    );

    runner
        .apply_system_document_preserving_patch(&system)
        .unwrap();

    assert_eq!(
        (
            runner.aux_bindings.clone(),
            runner.shift_aux_bindings.clone()
        ),
        bindings
    );
}

#[test]
pub(crate) fn preset_load_preserves_local_midi_selection_without_select_effects() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner.midi.output_id = Some("local-out".into());
    runner.midi.input_id = Some("local-in".into());

    let messages = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadPresetResult {
                name: "Patch".into(),
                payload: Some(patch_with(
                    &runner,
                    json!({
                        "runtimeConfig": {
                            "midi": {
                                "enabled": false,
                                "outId": "preset-out",
                                "inId": "preset-in"
                            },
                            "layers": [{ "build": { "behaviorId": "sequencer" } }]
                        }
                    }),
                )),
            },
        })
        .unwrap();

    assert!(runner.midi.enabled);
    assert_eq!(runner.midi.output_id.as_deref(), Some("local-out"));
    assert_eq!(runner.midi.input_id.as_deref(), Some("local-in"));
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::MidiSelectOutput { .. }
                    | RuntimePlatformEffect::MidiSelectInput { .. }
            ))
    )));
}

#[test]
pub(crate) fn patch_load_swaps_active_engine_state_to_loaded_behavior() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadPresetResult {
                name: "Keys".into(),
                payload: Some(patch_with(
                    &runner,
                    json!({
                        "runtimeConfig": {
                            "activeLayerIndex": 0,
                            "layers": [{ "build": { "behaviorId": "keys" } }]
                        }
                    }),
                )),
            },
        })
        .unwrap();

    let snapshot = runner.snapshot().unwrap();
    assert_eq!(snapshot["activeBehavior"], "keys");
    assert_eq!(snapshot["gridInteraction"], "momentary");
}

#[test]
pub(crate) fn patch_envelope_device_fields_do_not_override_local_device_config() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.display.ui.display_brightness = 2;
    runner.audio_io.audio_outputs = AudioOutputSet::from_flags(true, true, false).unwrap();

    let patch = patch_with(
        &runner,
        json!({ "runtimeConfig": {
            "activeBehavior": "sequencer",
            "layers": [{ "build": { "behaviorId": "sequencer" } }]
        } }),
    );
    let mut claiming = patch.clone();
    claiming["runtimeConfig"]["displayBrightness"] = json!(15);
    claiming["runtimeConfig"]["usb"] = json!({ "midiOutEnabled": true });
    assert!(runner
        .apply_patch_payload_preserving_device(claiming)
        .is_err());
    runner.apply_patch_payload_preserving_device(patch).unwrap();

    assert_eq!(runner.active_behavior().id(), "sequencer");
    assert_eq!(runner.display.ui.display_brightness, 2);
    assert_eq!(
        runner.audio_io.audio_outputs,
        AudioOutputSet::from_flags(true, true, false).unwrap()
    );
}

#[test]
pub(crate) fn recovery_and_backup_payloads_are_patch_only() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let effect = runner.recovery_save_effect().unwrap();
    let payload = match effect {
        Some(RuntimePlatformEffect::StoreSaveRecovery { payload }) => payload,
        _ => panic!("unexpected effect"),
    };
    assert_eq!(payload["kind"], "octessera.patch");
    assert_eq!(payload["schemaVersion"], 2);
    assert!(payload["runtimeConfig"].get("usb").is_none());
    assert!(payload["runtimeConfig"].get("midi").is_none());

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.config_dirty = true;
    let messages = runner.messages_with_snapshot().unwrap();
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveBackup { payload }
                    if payload["kind"] == "octessera.patch"
                        && payload["schemaVersion"] == 2
                        && payload["runtimeConfig"].get("usb").is_none()
                        && payload["runtimeConfig"].get("midi").is_none()
            ))
    )));
}

#[test]
pub(crate) fn preset_name_edit_counts_multi_byte_characters_as_one_slot() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.patch_store.preset_draft_name = "Café".into();
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("system.draftName"));
    let edited_row = |runner: &NativeRunner| {
        let snapshot = runner.menu.snapshot();
        let row = snapshot.rows[snapshot.selected_row.unwrap()]
            .clone()
            .unwrap();
        (row.value, row.text_cursor)
    };
    let turn = json!({ "type": "encoder_turn", "id": "main", "delta": 1 });
    let delete = [
        json!({ "type": "button_shift", "pressed": true }),
        json!({ "type": "button_a", "pressed": true }),
        json!({ "type": "button_a", "pressed": false }),
        json!({ "type": "button_shift", "pressed": false }),
    ];

    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(edited_row(&runner), ("Café".into(), Some(5)));

    device_input(&mut runner, turn.clone());
    assert_eq!(edited_row(&runner), ("CaféA".into(), Some(5)));

    for input in delete.clone() {
        device_input(&mut runner, input);
    }
    assert_eq!(edited_row(&runner), ("CafA".into(), Some(3)));

    device_input(&mut runner, turn);
    assert_eq!(edited_row(&runner), ("CafB".into(), Some(3)));

    for _ in 0..3 {
        for input in delete.clone() {
            device_input(&mut runner, input);
        }
    }
    assert_eq!(edited_row(&runner), ("B".into(), Some(0)));
}

#[test]
fn preset_save_mode_keeps_its_overwrite_wire_string() {
    for wire in [
        json!({"type": "store_save_preset", "name": "A", "payload": {}, "revision": 3, "mode": "overwrite"}),
        json!({"type": "store_save_preset", "name": "A", "payload": {}, "revision": 3, "mode": null}),
    ] {
        let effect: RuntimePlatformEffect = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&effect).unwrap(), wire);
    }
    let unset: RuntimePlatformEffect = serde_json::from_value(
        json!({"type": "store_save_preset", "name": "A", "payload": {}, "revision": 3}),
    )
    .unwrap();
    assert!(matches!(
        unset,
        RuntimePlatformEffect::StoreSavePreset { mode: None, .. }
    ));
    assert!(serde_json::from_value::<RuntimePlatformEffect>(
        json!({"type": "store_save_preset", "name": "A", "payload": {}, "revision": 3, "mode": "append"})
    )
    .is_err());
}

#[test]
fn default_save_mode_keeps_its_deferred_wire_string() {
    for wire in [
        json!({"type": "store_save_default", "payload": {}, "mode": "deferred"}),
        json!({"type": "store_save_default", "payload": {}, "mode": null}),
    ] {
        let effect: RuntimePlatformEffect = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(&effect).unwrap(), wire);
    }
    let unset: RuntimePlatformEffect =
        serde_json::from_value(json!({"type": "store_save_default", "payload": {}})).unwrap();
    assert!(matches!(
        unset,
        RuntimePlatformEffect::StoreSaveDefault { mode: None, .. }
    ));
    assert!(serde_json::from_value::<RuntimePlatformEffect>(
        json!({"type": "store_save_default", "payload": {}, "mode": "later"})
    )
    .is_err());
}

#[test]
pub(crate) fn rename_onto_another_preset_asks_to_overwrite_it_and_renames_with_overwrite() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.patch_store.preset_names = vec!["Alpha".into(), "Beta".into()];
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.renamePick.Alpha"));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let confirm_rename = |runner: &mut NativeRunner, draft: &str| {
        runner.patch_store.preset_draft_name = draft.into();
        runner.rebuild_menu();
        assert!(runner.menu.focus_item_key("preset.rename.apply"));
        let opened = device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
        let display = snapshot_from(&opened)["display"].clone();
        assert_eq!(display["title"], "Confirm Rename");
        let effects = confirm_current_dialog(runner)
            .into_iter()
            .find_map(|message| match message {
                RunnerMessage::PlatformEffects { effects } => Some(effects),
                _ => None,
            })
            .expect("rename effect");
        runner.patch_store.preset_rename_source = Some("Alpha".into());
        (display["lines"].clone(), effects)
    };

    let (lines, effects) = confirm_rename(&mut runner, " Beta ");
    assert_eq!(
        lines.as_array().unwrap()[..2],
        [json!("Overwrite preset Beta"), json!("with Alpha?")]
    );
    assert_eq!(
        effects,
        vec![RuntimePlatformEffect::StoreRenamePreset {
            from: "Alpha".into(),
            name: "Beta".into(),
            mode: Some(crate::PresetSaveMode::Overwrite),
        }]
    );

    let (lines, effects) = confirm_rename(&mut runner, "Gamma");
    assert_eq!(lines.as_array().unwrap()[0], json!("Rename Alpha to"));
    assert_eq!(
        effects,
        vec![RuntimePlatformEffect::StoreRenamePreset {
            from: "Alpha".into(),
            name: "Gamma".into(),
            mode: None,
        }]
    );
}
