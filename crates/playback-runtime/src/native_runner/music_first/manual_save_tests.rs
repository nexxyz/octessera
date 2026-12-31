use super::super::*;
use crate::native_menu::PlatformAction;
use crate::tests::support::FakeHost;

fn dispatch(
    runner: &mut NativeRunner,
    runtime: &mut crate::PlaybackRuntime,
    host: &mut FakeHost,
    input: Value,
) -> crate::RuntimeIngest {
    runtime
        .dispatch_host_message_music_first(
            HostMessage::DeviceInput {
                input,
                request_snapshot: Some(false),
            },
            runner,
            host,
        )
        .unwrap()
}

fn press(
    runner: &mut NativeRunner,
    runtime: &mut crate::PlaybackRuntime,
    host: &mut FakeHost,
) -> crate::RuntimeIngest {
    dispatch(
        runner,
        runtime,
        host,
        json!({ "type": "encoder_press", "id": "main" }),
    )
}

fn turn(
    runner: &mut NativeRunner,
    runtime: &mut crate::PlaybackRuntime,
    host: &mut FakeHost,
    delta: i32,
) -> crate::RuntimeIngest {
    dispatch(
        runner,
        runtime,
        host,
        json!({ "type": "encoder_turn", "id": "main", "delta": delta }),
    )
}

fn playing_keys_runner(runtime: &mut crate::PlaybackRuntime, host: &mut FakeHost) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        host_saves_patches: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.rebuild_menu();
    for input in [
        json!({ "type": "button_s", "pressed": true }),
        json!({ "type": "button_s", "pressed": false }),
        json!({ "type": "grid_press", "x": 2, "y": 3 }),
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    ] {
        let _ = dispatch(&mut runner, runtime, host, input);
    }
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    assert!(!host.musical_events.is_empty());
    runner
}

fn confirm_action(
    runner: &mut NativeRunner,
    runtime: &mut crate::PlaybackRuntime,
    host: &mut FakeHost,
    key: &str,
) -> crate::RuntimeIngest {
    assert!(runner.menu.focus_item_key(key));
    let opened = press(runner, runtime, host);
    assert!(!opened
        .messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::Snapshot { .. })));
    let _ = turn(runner, runtime, host, 1);
    press(runner, runtime, host)
}

#[test]
fn default_save_confirmation_cancels_or_emits_only_metadata_after_confirm() {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut runner = playing_keys_runner(&mut runtime, &mut host);
    let serialization_calls = runner.behavior_state_serialization_calls.get();
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("default.save"));
    let _ = press(&mut runner, &mut runtime, &mut host);
    let cancelled = press(&mut runner, &mut runtime, &mut host);
    assert!(cancelled
        .messages
        .iter()
        .all(|message| !matches!(message, RunnerMessage::PlatformEffects { .. })));
    assert!(runner.take_manual_save_request().is_none());
    assert_eq!(
        runner.behavior_state_serialization_calls.get(),
        serialization_calls
    );

    let confirmed = confirm_action(&mut runner, &mut runtime, &mut host, "default.save");
    assert!(confirmed
        .messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::RuntimeStatus { .. })));
    assert!(confirmed
        .messages
        .iter()
        .all(|message| !matches!(message, RunnerMessage::Snapshot { .. })));
    assert!(host.effects.is_empty());
    assert_eq!(
        runner.take_manual_save_request(),
        Some(NativeManualSaveRequest::Default)
    );
    assert!(runner.take_manual_save_request().is_none());
    assert_eq!(
        runner.behavior_state_serialization_calls.get(),
        serialization_calls
    );
}

#[test]
fn default_save_with_an_accepted_write_keeps_the_save_in_progress_feedback() {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut runner = playing_keys_runner(&mut runtime, &mut host);
    runner.mark_config_dirty();
    let revision = runner.config_revision;
    let payload = std::sync::Arc::new(
        runner
            .capture_config_snapshot()
            .into_portable_patch_payload()
            .unwrap(),
    );
    assert!(runner.register_native_default_write("accepted-default", revision, true));
    assert!(runner.attach_native_default_write_payload("accepted-default", revision, payload,));
    runner.rebuild_menu();
    let _ = confirm_action(&mut runner, &mut runtime, &mut host, "default.save");

    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Still saving. Try again in a few seconds.")
    );
    assert!(runner.take_manual_save_request().is_none());
}

#[test]
fn preset_save_actions_freeze_cleaned_target_overwrite_mode_and_rename_source() {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut runner = playing_keys_runner(&mut runtime, &mut host);
    let serialization_calls = runner.behavior_state_serialization_calls.get();
    runner.patch_store.preset_names = vec!["Source".into(), "Other".into()];
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.renamePick.Source"));
    let _ = press(&mut runner, &mut runtime, &mut host);

    runner.patch_store.preset_draft_name = "  Morning set  ".into();
    runner.rebuild_menu();
    let save_as = confirm_action(&mut runner, &mut runtime, &mut host, "preset.saveAs.save");
    assert!(save_as
        .messages
        .iter()
        .all(|message| !matches!(message, RunnerMessage::Snapshot { .. })));
    assert_eq!(
        runner.take_manual_save_request(),
        Some(NativeManualSaveRequest::Preset {
            name: "Morning set".into(),
            mode: None,
            rename_from: None,
        })
    );

    runner.patch_store.current_preset_name = Some("Alpha".into());
    runner.rebuild_menu();
    let save_current = confirm_action(&mut runner, &mut runtime, &mut host, "preset.saveCurrent");
    assert!(save_current
        .messages
        .iter()
        .all(|message| !matches!(message, RunnerMessage::Snapshot { .. })));
    assert_eq!(
        runner.take_manual_save_request(),
        Some(NativeManualSaveRequest::Preset {
            name: "Alpha".into(),
            mode: Some(crate::PresetSaveMode::Overwrite),
            rename_from: None,
        })
    );

    runner.rebuild_menu();
    runner.patch_store.preset_draft_name = "  Target  ".into();
    runner.rebuild_menu();
    let rename = confirm_action(&mut runner, &mut runtime, &mut host, "preset.rename.apply");
    assert!(rename
        .messages
        .iter()
        .all(|message| !matches!(message, RunnerMessage::Snapshot { .. })));
    assert_eq!(
        runner.take_manual_save_request(),
        Some(NativeManualSaveRequest::Preset {
            name: "Target".into(),
            mode: None,
            rename_from: Some("Source".into()),
        })
    );
    assert!(host.effects.is_empty());
    assert_eq!(
        runner.behavior_state_serialization_calls.get(),
        serialization_calls
    );
}

#[test]
fn save_as_onto_an_existing_preset_name_asks_to_overwrite_it() {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut runner = playing_keys_runner(&mut runtime, &mut host);
    runner.patch_store.preset_names = vec!["Morning set".into()];
    let mut dialog_for = |runner: &mut NativeRunner, draft: &str| {
        runner.display.confirm_dialog = None;
        runner.patch_store.preset_draft_name = draft.into();
        runner.rebuild_menu();
        assert!(runner.menu.focus_item_key("preset.saveAs.save"));
        let _ = press(runner, &mut runtime, &mut host);
        runner
            .display
            .confirm_dialog
            .as_ref()
            .unwrap()
            .lines
            .join(" ")
    };

    assert_eq!(
        dialog_for(&mut runner, " Morning set "),
        "Overwrite preset Morning set?"
    );
    assert_eq!(
        dialog_for(&mut runner, "Evening set"),
        "Save preset Evening set?"
    );
}

#[test]
fn save_as_refuses_a_new_preset_past_the_backup_limit_but_still_overwrites() {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut runner = playing_keys_runner(&mut runtime, &mut host);
    runner.patch_store.preset_names = (0..crate::USER_DATA_MAX_PRESETS)
        .map(|index| format!("P{index:03}"))
        .collect();
    let save_as = |runner: &mut NativeRunner,
                   runtime: &mut crate::PlaybackRuntime,
                   host: &mut FakeHost,
                   draft: &str| {
        runner.display.confirm_dialog = None;
        runner.patch_store.preset_draft_name = draft.into();
        runner.rebuild_menu();
        assert!(runner.menu.focus_item_key("preset.saveAs.save"));
        let _ = press(runner, runtime, host);
    };

    save_as(&mut runner, &mut runtime, &mut host, "One too many");
    assert!(runner.display.confirm_dialog.is_none());
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Not saved: 256 presets max. Delete one first."
    );
    assert!(!host
        .effects
        .iter()
        .any(|effect| matches!(effect, RuntimePlatformEffect::StoreSavePreset { .. })));

    save_as(&mut runner, &mut runtime, &mut host, "P007");
    assert_eq!(
        runner
            .display
            .confirm_dialog
            .as_ref()
            .unwrap()
            .lines
            .join(" "),
        "Overwrite preset P007?"
    );

    runner.display.confirm_dialog = None;
    runner.display.toast = None;
    runner.patch_store.current_preset_name = Some("Deleted on the card".into());
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.saveCurrent"));
    let _ = press(&mut runner, &mut runtime, &mut host);
    assert!(runner.display.confirm_dialog.is_none());
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Not saved: 256 presets max. Delete one first."
    );
}

#[test]
fn save_as_and_rename_onto_an_existing_preset_request_an_overwrite() {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut runner = playing_keys_runner(&mut runtime, &mut host);
    runner.patch_store.preset_names = vec!["Source".into(), "Other".into()];

    runner.patch_store.preset_draft_name = " Other ".into();
    runner.rebuild_menu();
    let _ = confirm_action(&mut runner, &mut runtime, &mut host, "preset.saveAs.save");
    assert_eq!(
        runner.take_manual_save_request(),
        Some(NativeManualSaveRequest::Preset {
            name: "Other".into(),
            mode: Some(crate::PresetSaveMode::Overwrite),
            rename_from: None,
        })
    );

    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.renamePick.Source"));
    let _ = press(&mut runner, &mut runtime, &mut host);
    runner.patch_store.preset_draft_name = "Other".into();
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.rename.apply"));
    let _ = press(&mut runner, &mut runtime, &mut host);
    assert_eq!(
        runner
            .display
            .confirm_dialog
            .as_ref()
            .unwrap()
            .lines
            .join(" "),
        "Overwrite preset Other with Source?"
    );
    let _ = turn(&mut runner, &mut runtime, &mut host, 1);
    let _ = press(&mut runner, &mut runtime, &mut host);
    assert_eq!(
        runner.take_manual_save_request(),
        Some(NativeManualSaveRequest::Preset {
            name: "Other".into(),
            mode: Some(crate::PresetSaveMode::Overwrite),
            rename_from: Some("Source".into()),
        })
    );
}

#[test]
fn a_default_save_refused_while_a_manual_save_is_pending_keeps_the_shown_save_failure() {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut runner = playing_keys_runner(&mut runtime, &mut host);
    runner
        .display
        .shown_save_failures
        .push(crate::RuntimeOperation::StoreSaveDefault);
    runner.pending.manual_save_request = Some(NativeManualSaveRequest::Default);
    runner.rebuild_menu();
    let _ = confirm_action(&mut runner, &mut runtime, &mut host, "default.save");

    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Still saving. Try again in a few seconds.")
    );
    assert_eq!(
        runner.display.shown_save_failures,
        vec![crate::RuntimeOperation::StoreSaveDefault]
    );
}

#[test]
fn an_aux_rename_apply_after_a_finished_rename_saves_nothing() {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut runner = playing_keys_runner(&mut runtime, &mut host);
    runner.patch_store.preset_names = vec!["Other".into()];
    runner.patch_store.preset_draft_name = "Other".into();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: None,
        press_action: Some(NativeMenuAction::PlatformEffect(
            PlatformAction::PresetRenameApply,
        )),
    });

    let _ = dispatch(
        &mut runner,
        &mut runtime,
        &mut host,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );

    assert!(runner.display.confirm_dialog.is_none());
    assert!(runner.take_manual_save_request().is_none());
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "No preset picked"
    );
}

#[test]
fn renaming_a_preset_to_its_own_name_requests_no_overwrite() {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    let mut host = FakeHost::default();
    let mut runner = playing_keys_runner(&mut runtime, &mut host);
    runner.patch_store.preset_names = vec!["Source".into()];
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.renamePick.Source"));
    let _ = press(&mut runner, &mut runtime, &mut host);
    runner.rebuild_menu();
    let _ = confirm_action(&mut runner, &mut runtime, &mut host, "preset.rename.apply");

    assert_eq!(
        runner.take_manual_save_request(),
        Some(NativeManualSaveRequest::Preset {
            name: "Source".into(),
            mode: None,
            rename_from: Some("Source".into()),
        })
    );
}
