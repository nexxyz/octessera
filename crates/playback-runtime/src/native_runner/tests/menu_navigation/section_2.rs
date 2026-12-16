use super::*;
use crate::oled_frame::TOAST_RECT;

#[test]
pub(crate) fn system_sound_master_volume_edit_via_menu() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("masterVolume"));

    let edit = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(snapshot_from(&edit)["display"]["editing"], true);

    let coarse_volume = (i32::from(runner.display.ui.master_volume) + 26 * 5).min(100);
    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_turn", "delta": 26, "id": "main" }),
        request_snapshot: None,
    });
    assert_eq!(i32::from(runner.display.ui.master_volume), coarse_volume);

    let exit = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(snapshot_from(&exit)["display"]["editing"], false);
    assert_eq!(snapshot_from(&exit)["display"]["title"], "/SYS/Audio");
}

#[test]
pub(crate) fn fn_aux_binds_selected_param_and_aux_turn_edits_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("transport.bpm"));
    let start = runner.menu.number_for_key("transport.bpm").unwrap();

    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": -10 }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );

    assert_eq!(
        runner.menu.number_for_key("transport.bpm"),
        Some(start - 10)
    );
    let snapshot = snapshot_from(&messages);
    let toast = snapshot["display"]["toast"].as_str().unwrap_or("");
    assert!(!toast.is_empty());
    assert!(toast.chars().count() <= TOAST_RECT.columns());
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["auxBindings"]["aux1"]["turnKey"],
        "transport.bpm"
    );
}

#[test]
pub(crate) fn fn_aux_binds_selected_action_and_aux_press_executes_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("instruments.0.reset"));

    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    let opened = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    assert_eq!(snapshot_from(&opened)["display"]["title"], "Confirm Reset");
    runner.instruments[0].kind = InstrumentType::Sampler;
    confirm_current_dialog(&mut runner);

    assert_eq!(runner.instruments[0].kind, InstrumentType::None);
}

#[test]
pub(crate) fn fn_aux_on_the_build_reset_row_binds_its_layers_reset() {
    use super::super::bound_behavior_actions::{select_layer, twinkle_l5_runner, L5};
    let mut runner = twinkle_l5_runner();
    assert!(runner.menu.focus_item_key("behavior.reset"));
    held(&mut runner, "button_fn", |runner| {
        device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    });
    select_layer(&mut runner, 0);

    assert_eq!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.press_action.clone()),
        Some(NativeMenuAction::ResetLayerBehavior { layer_index: L5 })
    );
    assert_eq!(
        runner.patch_payload().unwrap()["runtimeConfig"]["auxBindings"]["aux1"]["pressAction"],
        json!({ "kind": "reset_behavior", "layer": 4 })
    );
}

#[test]
pub(crate) fn edit_mode_keeps_the_row_on_one_line() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("masterVolume"));
    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_press", "id": "main" }),
        request_snapshot: None,
    });
    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_turn", "delta": 3, "id": "main" }),
        request_snapshot: None,
    });
    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_press", "id": "main" }),
        request_snapshot: None,
    });

    let edit = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let snapshot = snapshot_from(&edit);
    assert_eq!(snapshot["display"]["editing"], true);
    let row = snapshot["selectedRow"].as_u64().unwrap() as usize;
    let line = snapshot["display"]["lines"][row].as_str().unwrap();
    assert!(line.starts_with("  Master Vol "), "{line}");
    assert!(!line.contains('*'), "{line}");
    assert_eq!(snapshot["display"]["rows"][row]["label"], "Master Vol");
}

#[test]
pub(crate) fn midi_sync_mode_edits_through_menu() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("midiSyncMode"));

    assert_eq!(runner.transport.sync_source, SyncSource::Internal);

    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_press", "id": "main" }),
        request_snapshot: None,
    });
    let changed = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );

    assert_eq!(runner.transport.sync_source, SyncSource::External);
    assert_eq!(
        snapshot_from(&changed)["settings"]["midi"]["syncMode"],
        "external"
    );
}

#[test]
pub(crate) fn system_menu_refresh_list_emits_store_list_effect() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("preset.refresh"));

    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );

    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects == &vec![RuntimePlatformEffect::StoreListPresets]
    )));
}

#[test]
pub(crate) fn system_menu_midi_panic_emits_panic_effect() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("midi.panic"));

    let opened = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(snapshot_from(&opened)["display"]["title"], "Confirm Panic");
    let messages = confirm_current_dialog(&mut runner);

    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects == &vec![RuntimePlatformEffect::MidiPanic]
    )));
}

#[test]
pub(crate) fn reset_behavior_action_shows_feedback() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    runner
        .execute_menu_action(NativeMenuAction::ResetBehavior)
        .unwrap();

    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "L1: Behavior reset"
    );
}
