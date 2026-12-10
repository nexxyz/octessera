use super::*;
use crate::native_menu::{FactoryLoadKind, PlatformAction};

#[test]
pub(crate) fn save_current_uses_loaded_preset_name() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadPresetResult {
                name: "Alpha".into(),
                payload: Some(patch_with(
                    &runner,
                    json!({ "runtimeConfig": { "activeBehavior": "sequencer" } }),
                )),
            },
        })
        .unwrap();
    assert!(runner.menu.focus_item_key("preset.saveCurrent"));

    let opened = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(snapshot_from(&opened)["display"]["title"], "Confirm Save");
    let messages = confirm_current_dialog(&mut runner);

    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if matches!(
                effects.as_slice(),
                [RuntimePlatformEffect::StoreSavePreset { name, mode, .. }]
                    if name == "Alpha" && *mode == Some(crate::PresetSaveMode::Overwrite)
            )
    )));
}

#[test]
pub(crate) fn native_store_and_action_toasts_cover_common_confirmation_results() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    assert!(runner.menu.focus_item_key("preset.saveCurrent"));
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(!messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::PlatformEffects { .. })));
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "No preset loaded"
    );

    let _ = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadPresetResult {
                name: "Alpha".into(),
                payload: Some(patch_with(
                    &runner,
                    json!({ "runtimeConfig": { "activeBehavior": "sequencer" } }),
                )),
            },
        })
        .unwrap();
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Loaded Alpha"
    );

    let _ = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SavePresetResult {
                name: "Alpha".into(),
                outcome: "overwritten".into(),
            },
        })
        .unwrap();
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Saved Alpha"
    );

    let _ = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::DeletePresetResult {
                name: "Alpha".into(),
                ok: true,
            },
        })
        .unwrap();
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Deleted Alpha"
    );
}

#[test]
pub(crate) fn midi_panic_and_synth_preset_actions_show_toasts() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let effect = runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(PlatformAction::MidiPanic))
        .unwrap();
    assert_eq!(effect, Some(RuntimePlatformEffect::MidiPanic));
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "MIDI panic sent"
    );

    runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(
            PlatformAction::FactoryInstrumentLoad {
                kind: FactoryLoadKind::SynthPreset,
                slot: 0,
                id: "saw_lead".into(),
            },
        ))
        .unwrap();
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Loaded I1 synth saw_lead"
    );
}

#[test]
pub(crate) fn preset_save_as_uses_text_draft_name() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.patch_store.preset_draft_name = "Jam A".into();
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.saveAs.save"));

    let opened = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(snapshot_from(&opened)["display"]["title"], "Confirm Save");
    let messages = confirm_current_dialog(&mut runner);

    assert_eq!(runner.patch_store.preset_draft_name, "Jam A");
    let payload = messages
        .iter()
        .find_map(|message| match message {
            RunnerMessage::PlatformEffects { effects } => {
                effects.iter().find_map(|effect| match effect {
                    RuntimePlatformEffect::StoreSavePreset {
                        name,
                        mode,
                        payload,
                        ..
                    } if name == "Jam A" && mode.is_none() => Some(payload),
                    _ => None,
                })
            }
            _ => None,
        })
        .expect("preset save payload");
    assert_eq!(payload["kind"], "octessera.patch");
    assert_eq!(payload["schemaVersion"], 2);
}

#[test]
pub(crate) fn fresh_save_as_preset_name_uses_timestamp_format() {
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    assert!(is_timestamp_preset_name(
        &runner.patch_store.preset_draft_name
    ));
    assert!(is_timestamp_preset_name(&clean_preset_name("   ")));
}

#[test]
pub(crate) fn preset_save_as_uses_fresh_timestamp_draft_name() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let draft_name = runner.patch_store.preset_draft_name.clone();
    assert!(is_timestamp_preset_name(&draft_name));
    assert!(runner.menu.focus_item_key("preset.saveAs.save"));

    let opened = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(snapshot_from(&opened)["display"]["title"], "Confirm Save");
    let messages = confirm_current_dialog(&mut runner);

    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if matches!(
                effects.as_slice(),
                [RuntimePlatformEffect::StoreSavePreset { name, mode, .. }]
                    if name == &draft_name && mode.is_none()
            )
    )));
}

pub(crate) fn is_timestamp_preset_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 17
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 4 | 7 | 10) || byte.is_ascii_digit())
}

#[test]
pub(crate) fn preset_rename_pick_sets_new_name_and_apply_renames_the_stored_preset() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.patch_store.preset_names = vec!["Alpha".into()];
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.renamePick.Alpha"));

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );

    assert_eq!(
        runner.patch_store.preset_rename_source.as_deref(),
        Some("Alpha")
    );
    assert_eq!(runner.patch_store.preset_draft_name, "Alpha");
    runner.patch_store.preset_draft_name = "Alpha A".into();
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.rename.apply"));

    let opened = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(snapshot_from(&opened)["display"]["title"], "Confirm Rename");
    let messages = confirm_current_dialog(&mut runner);

    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects == &vec![RuntimePlatformEffect::StoreRenamePreset {
                from: "Alpha".into(),
                name: "Alpha A".into(),
                mode: None,
            }]
    )));

    let messages = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::RenamePresetResult {
                from: "Alpha".into(),
                name: "Alpha A".into(),
            },
        })
        .unwrap();

    assert!(!messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::PlatformEffects { .. })));
    assert_eq!(runner.patch_store.preset_names, vec!["Alpha A"]);
    assert_eq!(runner.patch_store.preset_rename_source, None);
    assert_eq!(runner.patch_store.current_preset_name, None);
    assert_eq!(
        runner.display.toast.as_ref().unwrap().message,
        "Renamed to Alpha A"
    );
}

#[test]
pub(crate) fn rejected_default_patch_keeps_the_runner_and_reports_the_compose_error() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let before = runner.config_payload();
    let documents = split_system_patch_documents(&before).unwrap();
    let mut patch = documents.patch;
    patch["runtimeConfig"]["linkLfos"]
        .as_array_mut()
        .unwrap()
        .pop();
    let expected = compose_system_patch_documents(&documents.system, &patch).unwrap_err();

    let result = runner
        .apply_default_patch_result_for_runtime(RuntimeStoreResult::LoadDefaultResult {
            payload: Some(patch),
        })
        .unwrap();

    assert_eq!(runner.config_payload(), before);
    assert!(runner.display.runtime_error_presentation.is_some());
    assert!(
        matches!(&result, RuntimeStoreResult::RuntimeFailure { error }
            if error.code == crate::RuntimeErrorCode::InvalidPayload
                && error.message.as_deref() == Some(expected.as_str())),
        "{result:?}"
    );
    assert!(runner.outbox.drain_platform_effects().is_empty());
}

#[test]
fn deleting_the_preset_picked_to_rename_drops_the_pick() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.patch_store.preset_names = vec!["Alpha".into(), "Beta".into()];
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.renamePick.Alpha"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(runner.menu.item_for_key("preset.rename.apply").is_some());

    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::DeletePresetResult {
                name: "Alpha".into(),
                ok: true,
            },
        })
        .unwrap();

    assert_eq!(runner.patch_store.preset_rename_source, None);
    assert!(runner.menu.item_for_key("preset.rename.apply").is_none());
}

fn draft_name_rows(runner: &NativeRunner) -> Vec<String> {
    ["preset.library.saveAs", "preset.library.rename"]
        .iter()
        .flat_map(|group| runner.menu.item_for_key(group).unwrap().children)
        .filter(|item| item.key.as_deref() == Some("system.draftName"))
        .map(|item| match item.value {
            crate::native_menu::NativeMenuValue::Text { value, .. } => value,
            _ => panic!("the draft name row is text"),
        })
        .collect()
}

#[test]
fn save_as_name_and_rename_new_name_show_the_same_edited_draft() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.patch_store.preset_names = vec!["Alpha".into()];
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.renamePick.Alpha"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert_eq!(draft_name_rows(&runner), ["Alpha", "Alpha"]);

    runner.edit_menu_key("system.draftName", 1).unwrap();

    let draft = runner.patch_store.preset_draft_name.clone();
    assert_ne!(draft, "Alpha");
    assert_eq!(draft_name_rows(&runner), [draft.clone(), draft]);
}
