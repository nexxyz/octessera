use super::*;
use std::time::Duration;

fn make_backup_due(runner: &mut NativeRunner) {
    runner.patch_store.last_backup_save_at = runner
        .patch_store
        .last_backup_save_at
        .take()
        .and_then(|last| last.checked_sub(Duration::from_secs(300)));
}

#[test]
pub(crate) fn rolling_backups_default_on_and_follow_five_minute_cadence() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.rolling_backups);
    runner.config_dirty = true;

    let messages = runner.messages_with_snapshot().unwrap();
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveBackup { .. }
            ))
    )));

    runner.config_dirty = true;
    let messages = runner.messages_with_snapshot().unwrap();
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveBackup { .. }
            ))
    )));

    make_backup_due(&mut runner);
    let messages = runner.messages_with_snapshot().unwrap();
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveBackup { .. }
            ))
    )));
}

#[test]
pub(crate) fn rolling_backups_false_suppresses_backup_effects() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.rolling_backups = false;
    runner.config_dirty = true;
    runner.patch_store.last_backup_save_at = None;

    let messages = runner.messages_with_snapshot().unwrap();

    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveBackup { .. }
            ))
    )));
}

#[test]
pub(crate) fn native_menu_edit_emits_deferred_auto_save_when_enabled() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.auto_save_default = true;
    assert!(runner.menu.focus_item_key("transport.bpm"));
    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_press", "id": "main" }),
        request_snapshot: None,
    });
    runner.transport.transport = RuntimeTransportState::Playing;
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -10, "id": "main" }),
    );
    let _ = runner.send(HostMessage::DeviceInput {
        input: json!({ "type": "encoder_turn", "delta": -20, "id": "main" }),
        request_snapshot: None,
    });
    assert!(runner.config_dirty);
    assert!(runner.auto_save_default);
    assert!(runner.pending.pending_autosave_payload_due_at.is_some());
    assert!(!runner.restart_settings.has_pending_write());

    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if matches!(
                effects.as_slice(),
                [RuntimePlatformEffect::StoreSaveDefault { mode, .. }]
                    if matches!(mode, Some(crate::DefaultSaveMode::Deferred))
            )
    )));

    runner.make_deferred_work_due_now();
    let messages = runner.flush_deferred_menu_apply().unwrap();
    let saved_payload = messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::PlatformEffects { effects } => {
                effects.iter().find_map(|effect| match effect {
                    RuntimePlatformEffect::StoreSaveDefault {
                        payload,
                        mode: Some(crate::DefaultSaveMode::Deferred),
                    } => Some(payload),
                    _ => None,
                })
            }
            _ => None,
        })
        .expect("deferred patch save payload");
    assert_eq!(saved_payload, &runner.patch_payload().unwrap());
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
pub(crate) fn save_default_result_lights_auto_save_indicator_and_toast_scrolls() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.display.oled_mode = NativeOledMode::Normal;
    runner.display.oled_splash_text.clear();
    runner.display.oled_splash_until = None;
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SaveDefaultResult {
                ok: true,
                is_auto: Some(true),
            },
        })
        .unwrap();
    let snapshot = runner.snapshot().unwrap();
    assert_eq!(snapshot["settings"]["autoSaveFlash"], "flash");
    assert!(snapshot["display"]["toast"]
        .as_str()
        .unwrap()
        .contains("Patch saved"));

    runner.set_toast_for_test(
        "This is a very long toaster message that must scroll across the reserved status row",
    );
    let first = runner.snapshot().unwrap()["display"]["toast"].clone();
    runner.age_toast_state_for_test(1_000);
    let second = runner.snapshot().unwrap()["display"]["toast"].clone();
    assert_ne!(first, second);
}

#[test]
pub(crate) fn save_default_flash_expires_by_time_not_snapshot_count() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.display.oled_mode = NativeOledMode::Normal;
    runner.display.oled_splash_text.clear();
    runner.display.oled_splash_until = None;

    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SaveDefaultResult {
                ok: true,
                is_auto: Some(true),
            },
        })
        .unwrap();
    let serial = runner.snapshot().unwrap()["settings"]["autoSaveFlashSerial"]
        .as_u64()
        .unwrap();
    assert_eq!(
        runner.snapshot().unwrap()["settings"]["autoSaveFlash"],
        "flash"
    );

    runner.expire_auto_save_flash_for_test();
    let _ = runner.messages_without_snapshot().unwrap();

    let snapshot = runner.snapshot().unwrap();
    assert_eq!(snapshot["settings"]["autoSaveFlash"], "none");
    assert_eq!(
        snapshot["settings"]["autoSaveFlashSerial"]
            .as_u64()
            .unwrap(),
        serial
    );
}

#[test]
pub(crate) fn text_edit_turns_are_deferred_until_flush_or_exit() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.auto_save_default = true;
    runner.menu.open_labels(&["Build", "L1: life"]);
    runner.menu.select_label("Name");
    runner.menu.press();

    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 27, "id": "main" }),
    );

    assert_eq!(runner.layers[0].name, "life");
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.iter().any(|effect| matches!(
                effect,
                RuntimePlatformEffect::StoreSaveDefault { .. }
            ))
    )));

    runner.make_deferred_work_due_now();
    runner.flush_deferred_menu_apply().unwrap();

    assert_eq!(runner.layers[0].name, "lifea");
    assert!(!runner.layers[0].auto_name);
}

#[test]
pub(crate) fn deferred_text_edit_survives_leaving_name_row_before_flush() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.open_labels(&["Build", "L1: life"]);
    runner.menu.select_label("Name");
    runner.menu.press();

    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 27, "id": "main" }),
    );
    runner.menu.back();
    runner.menu.back();

    runner.make_deferred_work_due_now();
    runner.flush_deferred_menu_apply().unwrap();

    assert_eq!(runner.layers[0].name, "lifea");
    assert!(!runner.layers[0].auto_name);
}

#[test]
pub(crate) fn deferred_instrument_name_edit_survives_leaving_row() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    assert!(runner.menu.focus_item_key("instruments.0.name"));
    runner.menu.state.editing = true;
    runner.menu.turn_key("instruments.0.name", 27);
    runner
        .apply_or_schedule_menu_key("instruments.0.name")
        .unwrap();
    runner.menu.back();

    assert_eq!(runner.instruments[0].name, "Synth");

    runner.make_deferred_work_due_now();
    runner.flush_deferred_menu_apply().unwrap();

    assert_eq!(runner.instruments[0].name, "tynth");
    assert!(!runner.instruments[0].auto_name);
}

#[test]
pub(crate) fn deferred_bus_name_edit_survives_leaving_row() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[1].fx_type = "duck".into();
    runner.fx_buses[0].name = "Delay+Duck".into();
    runner.rebuild_menu();

    assert!(runner.menu.focus_item_key("mixer.buses.0.name"));
    runner.menu.state.editing = true;
    runner.menu.turn_key("mixer.buses.0.name", 27);
    runner
        .apply_or_schedule_menu_key("mixer.buses.0.name")
        .unwrap();
    runner.menu.back();

    assert_eq!(runner.fx_buses[0].name, "Delay+Duck");

    runner.make_deferred_work_due_now();
    runner.flush_deferred_menu_apply().unwrap();

    assert_eq!(runner.fx_buses[0].name, "eelay+Duck");
    assert!(!runner.fx_buses[0].auto_name);
}

/// Tapping tiles builds no save on the press or the release, whatever the layer plays; the save
/// follows once, with the taps in it.
#[test]
pub(crate) fn a_run_of_tile_taps_saves_once_after_it_on_every_behavior() {
    for behavior in ["sequencer", "looper", "life", "keys"] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.select_behavior(behavior).unwrap();
        runner.auto_save_default = true;
        runner.rolling_backups = false;
        runner.mark_config_clean();
        let before = runner.patch_payload().unwrap();
        let built = runner.behavior_state_serialization_calls.get();
        let mut messages = Vec::new();
        for kind in ["grid_press", "grid_release"].repeat(3) {
            messages.extend(device_input(
                &mut runner,
                json!({ "type": kind, "x": 2, "y": 5 }),
            ));
        }
        assert_eq!(saved_defaults(&messages), Vec::<Value>::new(), "{behavior}");
        assert_eq!(
            runner.behavior_state_serialization_calls.get(),
            built,
            "{behavior}"
        );

        let messages = runner.flush_pending_deferred_work_now().unwrap();

        let now = runner.patch_payload().unwrap();
        assert_eq!(
            saved_defaults(&messages),
            std::slice::from_ref(&now),
            "{behavior}"
        );
        if behavior == "sequencer" {
            assert_ne!(now, before);
        }
    }
}

fn saved_defaults(messages: &[RunnerMessage]) -> Vec<Value> {
    let effects = messages.iter().filter_map(|message| match message {
        RunnerMessage::PlatformEffects { effects } => Some(effects),
        _ => None,
    });
    effects
        .flatten()
        .filter_map(|effect| match effect {
            RuntimePlatformEffect::StoreSaveDefault { payload, .. } => Some(payload.clone()),
            _ => None,
        })
        .collect()
}
