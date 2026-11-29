use super::super::music_first::tests::playing_default;
use super::super::*;
use crate::tests::support::FakeHost;
use crate::{NativeStoreRequest, PlaybackRuntime, RuntimeIngest, RuntimeOperation};

mod system_edit;

fn dispatch_input(
    runner: &mut NativeRunner,
    runtime: &mut PlaybackRuntime,
    host: &mut FakeHost,
    input: Value,
) -> RuntimeIngest {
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
    runtime: &mut PlaybackRuntime,
    host: &mut FakeHost,
) -> RuntimeIngest {
    dispatch_input(
        runner,
        runtime,
        host,
        json!({ "type": "encoder_press", "id": "main" }),
    )
}

fn turn(
    runner: &mut NativeRunner,
    runtime: &mut PlaybackRuntime,
    host: &mut FakeHost,
) -> RuntimeIngest {
    dispatch_input(
        runner,
        runtime,
        host,
        json!({ "type": "encoder_turn", "id": "main", "delta": 1 }),
    )
}

fn prepare_native_rename() -> (NativeRunner, PlaybackRuntime, FakeHost, NativeStoreRequest) {
    let mut runner = playing_default();
    runner.rolling_backups = false;
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    runner.patch_store.preset_names = vec!["Source".into(), "Other".into()];
    runner.menu.rebuild(runner.menu_config());
    assert!(runner.menu.focus_item_key("preset.renamePick.Source"));
    let _ = press(&mut runner, &mut runtime, &mut host);
    runner.patch_store.preset_draft_name = "Target".into();
    runner.menu.rebuild(runner.menu_config());
    assert!(runner.menu.focus_item_key("preset.rename.apply"));
    let _ = press(&mut runner, &mut runtime, &mut host);
    let opened = runner.display.confirm_dialog.as_ref().unwrap();
    assert_eq!(opened.title, "Confirm Rename");
    let _ = turn(&mut runner, &mut runtime, &mut host);
    let prepared = press(&mut runner, &mut runtime, &mut host);
    assert!(prepared
        .messages
        .iter()
        .all(|message| !matches!(message, RunnerMessage::Snapshot { .. })));
    let request = runner.take_manual_save_request().unwrap();
    assert_eq!(
        request,
        NativeManualSaveRequest::Preset {
            name: "Target".into(),
            mode: None,
            rename_from: Some("Source".into()),
        }
    );
    register_native_write(runner, runtime, host, request)
}

fn prepare_native_save() -> (NativeRunner, PlaybackRuntime, FakeHost, NativeStoreRequest) {
    let mut runner = playing_default();
    runner.rolling_backups = false;
    let runtime = PlaybackRuntime::new(RuntimeConfig::default());
    runner.patch_store.preset_names = vec!["Source".into(), "Other".into()];
    runner.patch_store.preset_draft_name = "Target".into();
    let request = NativeManualSaveRequest::Preset {
        name: "Target".into(),
        mode: None,
        rename_from: None,
    };
    register_native_write(runner, runtime, FakeHost::default(), request)
}

fn register_native_write(
    mut runner: NativeRunner,
    mut runtime: PlaybackRuntime,
    host: FakeHost,
    request: NativeManualSaveRequest,
) -> (NativeRunner, PlaybackRuntime, FakeHost, NativeStoreRequest) {
    runner.mark_config_dirty();
    let native_request = runtime
        .next_native_store_request(RuntimeOperation::StoreSavePreset, runner.config_revision);
    assert!(runner.register_native_preset_write(
        native_request.request_id(),
        native_request.revision(),
        request,
    ));
    (runner, runtime, host, native_request)
}

fn identified(request_id: &str, revision: u64, result: RuntimeStoreResult) -> HostMessage {
    HostMessage::RuntimeResult {
        result: RuntimeStoreResult::Identified {
            result: Box::new(result),
            request_id: request_id.into(),
            revision: Some(revision),
        },
    }
}

fn save_result(request_id: &str, revision: u64, name: &str) -> HostMessage {
    let result = RuntimeStoreResult::SavePresetResult {
        name: name.into(),
        outcome: "created".into(),
    };
    identified(request_id, revision, result)
}

fn rename_result(request_id: &str, revision: u64, name: &str) -> HostMessage {
    let result = RuntimeStoreResult::RenamePresetResult {
        from: "Source".into(),
        name: name.into(),
    };
    identified(request_id, revision, result)
}

#[test]
fn matching_preset_result_uses_frozen_rename_context_and_authoritative_catalog_once() {
    let (mut runner, mut runtime, mut host, request) = prepare_native_rename();
    assert!(!runner.attach_native_preset_catalog(
        request.request_id(),
        request.revision(),
        vec!["Later".into(), "Other".into()],
    ));
    assert!(runner.attach_native_preset_catalog(
        request.request_id(),
        request.revision(),
        vec!["Later".into(), "Other".into(), "Target".into()],
    ));
    runner.patch_store.preset_rename_source = Some("Later".into());
    runner.patch_store.preset_draft_name = "Changed after queue".into();
    assert!(runner.menu.focus_item_key("preset.library.load"));
    assert!(matches!(
        runner.menu.press(),
        Some(crate::native_menu::NativeMenuPressResult::EnteredGroup)
    ));
    runner.menu.turn(1);
    assert_eq!(runner.menu.current_label(), Some("Other"));
    let rebuild_count = runner.menu.rebuild_count;
    let serialization_calls = runner.behavior_state_serialization_calls.get();

    let output = runtime
        .dispatch_host_message_music_first(
            rename_result(request.request_id(), request.revision(), "Target"),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert!(output
        .messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::RuntimeStatus { .. })));
    assert!(!output
        .messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::Snapshot { .. })));
    assert_eq!(runner.patch_store.current_preset_name, None);
    assert_eq!(
        runner.behavior_state_serialization_calls.get(),
        serialization_calls
    );
    assert_eq!(
        runner.patch_store.preset_names,
        vec!["Later", "Other", "Target"]
    );
    assert_eq!(
        runner.patch_store.preset_rename_source.as_deref(),
        Some("Later")
    );
    assert_eq!(runner.menu.current_label(), Some("Other"));
    assert_eq!(runner.menu.rebuild_count, rebuild_count);
    for key in [
        "preset.load",
        "preset.library.load",
        "preset.library.delete",
        "preset.library.rename",
    ] {
        let group = runner.menu.item_for_key(key).unwrap();
        assert!(group.children.iter().any(|item| item.label == "Later"));
        assert!(group.children.iter().any(|item| item.label == "Target"));
    }
    assert!(host.effects.is_empty());
    assert!(runner.display_scene_pending());
    let scene = runner.capture_display_scene().unwrap();
    let scene_generation = scene.generation();
    assert_eq!(
        scene.into_snapshot()["display"]["toast"],
        "Renamed to Target"
    );
    runner.acknowledge_display_scene(scene_generation);

    let duplicate = runtime
        .dispatch_host_message_music_first(
            rename_result(request.request_id(), request.revision(), "Target"),
            &mut runner,
            &mut host,
        )
        .unwrap();
    assert!(duplicate
        .messages
        .iter()
        .any(|message| matches!(message, RunnerMessage::Snapshot { .. })));
    assert_eq!(runner.menu.rebuild_count, rebuild_count);
    assert_eq!(
        runner.patch_store.preset_rename_source.as_deref(),
        Some("Later")
    );
    assert!(host.effects.is_empty());
}

#[test]
fn successful_saved_snapshot_does_not_report_newer_dirty_revision_as_saved() {
    let (mut runner, mut runtime, mut host, request) = prepare_native_save();
    assert!(runner.attach_native_preset_catalog(
        request.request_id(),
        request.revision(),
        vec!["Other".into(), "Source".into(), "Target".into()],
    ));
    let saved_revision = request.revision();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("instruments.0.synth.osc1.levelPct".into()),
        press_action: None,
    });
    let edit = dispatch_input(
        &mut runner,
        &mut runtime,
        &mut host,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    assert!(edit
        .messages
        .iter()
        .all(|message| !matches!(message, RunnerMessage::Snapshot { .. })));
    assert_eq!(runner.config_revision, saved_revision + 1);
    assert_eq!(runner.dirty_revision, Some(runner.config_revision));
    let dirty_revision = runner.dirty_revision;
    let newer_toast = runner.display.toast.as_ref().unwrap().message.clone();
    let flash_serial = runner.display.auto_save_flash_serial;

    let output = runtime
        .dispatch_host_message_music_first(
            save_result(request.request_id(), saved_revision, "Target"),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert!(output
        .messages
        .iter()
        .all(|message| !matches!(message, RunnerMessage::Snapshot { .. })));
    assert_eq!(runner.config_revision, saved_revision + 1);
    assert_eq!(runner.dirty_revision, dirty_revision);
    assert_eq!(
        runner.patch_store.preset_names,
        vec!["Other", "Source", "Target"]
    );
    assert_eq!(
        runner.patch_store.current_preset_name.as_deref(),
        Some("Target")
    );
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some(newer_toast.as_str())
    );
    assert_eq!(runner.display.auto_save_flash_serial, flash_serial);
    assert!(runner.display_scene_pending());
    assert!(host.effects.is_empty());
}

#[test]
fn wrong_native_preset_identity_or_target_leaves_the_pending_write_unchanged() {
    for wrong_target in [false, true] {
        let (mut runner, mut runtime, mut host, request) = prepare_native_rename();
        assert!(runner.attach_native_preset_catalog(
            request.request_id(),
            request.revision(),
            vec!["Source".into(), "Other".into(), "Target".into()],
        ));
        let baseline_names = runner.patch_store.preset_names.clone();
        let baseline_dirty = runner.dirty_revision;
        let baseline_toast = runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.clone());
        let request_id = if wrong_target {
            request.request_id()
        } else {
            "native-preset-unrelated"
        };
        let target = if wrong_target { "Different" } else { "Target" };

        let output = runtime
            .dispatch_host_message_music_first(
                rename_result(request_id, request.revision(), target),
                &mut runner,
                &mut host,
            )
            .unwrap();

        assert!(output
            .messages
            .iter()
            .any(|message| matches!(message, RunnerMessage::Snapshot { .. })));
        assert_eq!(runner.patch_store.preset_names, baseline_names);
        assert_eq!(runner.dirty_revision, baseline_dirty);
        assert_eq!(
            runner
                .display
                .toast
                .as_ref()
                .map(|toast| toast.message.clone()),
            baseline_toast
        );
        assert_eq!(
            runner
                .pending
                .native_preset_write
                .as_ref()
                .map(|write| write.request_id.as_str()),
            Some(request.request_id())
        );
        assert!(host.effects.is_empty(), "{:?}", host.effects);
    }
}

#[test]
fn matching_native_preset_success_without_authoritative_catalog_fails_closed() {
    let (mut runner, mut runtime, mut host, request) = prepare_native_save();
    let original_names = runner.patch_store.preset_names.clone();

    let output = runtime
        .dispatch_host_message_music_first(
            save_result(request.request_id(), request.revision(), "Target"),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert!(output.messages.iter().any(|message| matches!(message,
        RunnerMessage::Snapshot { snapshot }
            if snapshot["display"]["title"] == "PRESET LIST"
                && snapshot["display"]["lines"][0] == "Target was saved,"
    )));
    assert_eq!(runner.patch_store.preset_names, original_names);
    assert_eq!(runner.patch_store.current_preset_name, None);
    assert!(runner.pending.native_preset_write.is_none());
    assert!(host.effects.is_empty(), "{:?}", host.effects);
}

#[test]
fn a_finished_rename_keeps_the_loaded_patch_dirty_and_follows_only_its_own_name() {
    for (loaded, after) in [
        (Some("Source"), Some("Target")),
        (Some("Target"), None),
        (Some("Other"), Some("Other")),
    ] {
        let (mut runner, mut runtime, mut host, request) = prepare_native_rename();
        runner.patch_store.current_preset_name = loaded.map(str::to_owned);
        assert!(runner.attach_native_preset_catalog(
            request.request_id(),
            request.revision(),
            vec!["Other".into(), "Target".into()],
        ));
        let dirty_revision = runner.dirty_revision;
        assert!(dirty_revision.is_some());

        let output = runtime
            .dispatch_host_message_music_first(
                rename_result(request.request_id(), request.revision(), "Target"),
                &mut runner,
                &mut host,
            )
            .unwrap();

        assert!(!output
            .messages
            .iter()
            .any(|message| matches!(message, RunnerMessage::Snapshot { .. })));
        assert_eq!(runner.patch_store.preset_names, vec!["Other", "Target"]);
        assert_eq!(runner.patch_store.current_preset_name.as_deref(), after);
        assert!(
            runner.config_dirty,
            "a rename saves no part of the loaded patch"
        );
        assert_eq!(runner.dirty_revision, dirty_revision);
        assert_eq!(runner.patch_store.preset_rename_source, None);
        assert!(host.effects.is_empty());
    }
}

#[test]
fn a_finished_save_under_the_draft_name_drafts_a_fresh_name_for_the_next_save_as() {
    let (mut runner, mut runtime, mut host, request) = prepare_native_save();
    assert!(runner.attach_native_preset_catalog(
        request.request_id(),
        request.revision(),
        vec!["Other".into(), "Target".into()],
    ));

    let _ = runtime
        .dispatch_host_message_music_first(
            save_result(request.request_id(), request.revision(), "Target"),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert_eq!(
        runner.patch_store.current_preset_name.as_deref(),
        Some("Target")
    );
    assert_ne!(runner.patch_store.preset_draft_name, "Target");
    assert!(crate::is_valid_preset_name(
        &runner.patch_store.preset_draft_name
    ));
}

fn dirty_after_preset_save(auto_save: bool, native: bool) -> bool {
    let (mut runner, mut runtime, mut host, request) = prepare_native_save();
    runner.auto_save_default = auto_save;
    let (request_id, revision) = if native {
        assert!(runner.attach_native_preset_catalog(
            request.request_id(),
            request.revision(),
            vec!["Other".into(), "Source".into(), "Target".into()],
        ));
        (request.request_id().to_string(), request.revision())
    } else {
        runner.pending.native_preset_write = None;
        runner.mark_config_dirty();
        ("desktop-save".to_string(), runner.config_revision)
    };
    runtime
        .dispatch_host_message_music_first(
            save_result(&request_id, revision, "Target"),
            &mut runner,
            &mut host,
        )
        .unwrap();
    runner.config_dirty
}

#[test]
fn a_saved_preset_leaves_the_patch_owing_its_autosave_only_with_auto_save_on() {
    for native in [true, false] {
        assert!(dirty_after_preset_save(true, native), "native: {native}");
        assert!(!dirty_after_preset_save(false, native), "native: {native}");
    }
}
