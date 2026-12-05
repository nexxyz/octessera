use super::{platform_request, temp_store_dir, test_adapter};
use crate::persistence::valid_preset_name;
use playback_runtime::{HostAdapter, HostMessage, RuntimePlatformEffect, RuntimeStoreResult};
use std::time::Instant;

#[test]
fn preset_name_validation_rejects_unsafe_names() {
    assert!(valid_preset_name("default"));
    for name in [
        "../default",
        "presets/evil",
        r"C:\x",
        "",
        "   ",
        "bad/name",
        "bad\\name",
        "bad:name",
        "bad<name>",
        "bad>name",
        "bad\"name",
        "bad|name",
        "bad?name",
        "bad*name",
        "bad\nname",
        "bad.",
        "CON",
        "NUL.json",
        "COM1",
        "LPT9.txt",
    ] {
        assert!(!valid_preset_name(name), "{name:?}");
    }
}

#[test]
fn preset_host_paths_reject_unsafe_names_and_filter_list() {
    let (mut adapter, _) = test_adapter();
    adapter.store_dir = temp_store_dir("preset-safety");
    let presets = adapter.store_dir.join("presets");
    std::fs::create_dir_all(presets.join("patches")).unwrap();
    std::fs::write(presets.join("patches").join("safe.json"), "{}").unwrap();
    std::fs::write(presets.join("patches").join(" bad .json"), "{}").unwrap();
    std::fs::create_dir_all(presets.join("patches").join("folder.json")).unwrap();

    assert_eq!(
        adapter.list_preset_names().unwrap(),
        vec!["safe".to_string()]
    );
    for name in [
        "../default",
        "presets/evil",
        r"C:\x",
        "",
        "   ",
        "bad/name",
        "bad\\name",
        "bad:name",
        "bad<name>",
        "bad?name",
        "CON",
        "NUL.json",
        "bad\nname",
    ] {
        assert!(adapter.load_preset_payload(name).is_err(), "load {name:?}");
        assert!(
            adapter
                .save_preset_payload(name, &serde_json::json!({}))
                .is_err(),
            "save {name:?}"
        );
        assert!(
            adapter.delete_preset_payload(name).is_err(),
            "delete {name:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&adapter.store_dir);
}

#[test]
fn preset_store_uses_only_canonical_patch_files() {
    let (mut adapter, _) = test_adapter();
    adapter.store_dir = temp_store_dir("preset-patch-precedence");
    let presets = adapter.store_dir.join("presets");
    std::fs::create_dir_all(&presets).unwrap();
    std::fs::create_dir_all(presets.join("patches")).unwrap();
    std::fs::write(
        presets.join("patches").join("Jam.json"),
        r#"{"patch":true}"#,
    )
    .unwrap();
    assert_eq!(
        adapter.list_preset_names().unwrap(),
        vec!["Jam".to_string()]
    );
    assert_eq!(
        adapter.load_preset_payload("Jam").unwrap(),
        Some(serde_json::json!({ "patch": true }))
    );

    adapter
        .save_preset_payload("New", &serde_json::json!({ "kind": "octessera.patch" }))
        .unwrap();
    assert!(presets.join("patches").join("New.json").is_file());
    assert!(!presets.join("New.json").is_file());

    assert!(adapter.delete_preset_payload("Jam").unwrap());
    assert!(!presets.join("patches").join("Jam.json").exists());
    let _ = std::fs::remove_dir_all(&adapter.store_dir);
}

#[test]
fn preset_list_is_in_byte_order_and_skips_a_crashed_write_temp_file() {
    let (mut adapter, _) = test_adapter();
    adapter.store_dir = temp_store_dir("preset-list-order");
    let patches = adapter.store_dir.join("presets").join("patches");
    std::fs::create_dir_all(&patches).unwrap();
    for name in ["beta", "Alpha", "Zed", "10", "9"] {
        std::fs::write(patches.join(format!("{name}.json")), "{}").unwrap();
    }
    std::fs::write(patches.join(".Song.json.tmp-1-2"), "{\"half").unwrap();

    assert_eq!(
        adapter.list_preset_names().unwrap(),
        ["10", "9", "Alpha", "Zed", "beta"]
    );
    let _ = std::fs::remove_dir_all(&adapter.store_dir);
}

#[test]
fn a_missing_preset_loads_as_none_deletes_as_not_ok_and_refuses_a_rename() {
    let (mut adapter, _) = test_adapter();
    adapter.store_dir = temp_store_dir("preset-missing");

    assert_eq!(adapter.load_preset_payload("Gone").unwrap(), None);
    assert!(!adapter.delete_preset_payload("Gone").unwrap());
    assert_eq!(
        adapter.rename_preset_payload("Gone", "New").unwrap_err(),
        "Rename Gone failed: preset does not exist"
    );
    let _ = std::fs::remove_dir_all(&adapter.store_dir);
}

#[test]
fn a_failed_preset_overwrite_keeps_the_stored_preset_whole() {
    let (mut adapter, _) = test_adapter();
    adapter.store_dir = temp_store_dir("preset-failed-overwrite");
    adapter
        .save_preset_payload("Song", &serde_json::json!({ "take": 1 }))
        .unwrap();
    let patches = adapter.store_dir.join("presets").join("patches");
    let stored = patches.join("Song.json");
    let before = std::fs::read(&stored).unwrap();
    let mut permissions = std::fs::metadata(&stored).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&stored, permissions.clone()).unwrap();

    let failed = adapter.save_preset_payload("Song", &serde_json::json!({ "take": 2 }));

    assert!(failed.is_err());
    assert_eq!(std::fs::read(&stored).unwrap(), before);
    assert_eq!(std::fs::read_dir(&patches).unwrap().count(), 1);
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&stored, permissions).unwrap();
    let _ = std::fs::remove_dir_all(&adapter.store_dir);
}

#[test]
fn backup_save_rotates_to_latest_twenty_files() {
    let (mut adapter, _) = test_adapter();
    adapter.store_dir = temp_store_dir("backup-rotation");
    let backups = adapter.store_dir.join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    for index in 0..20 {
        std::fs::write(backups.join(format!("bak-{index:03}.json")), "{}").unwrap();
    }

    adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreSaveBackup {
            payload: serde_json::json!({ "latest": true }),
        }))
        .unwrap();

    let mut names = std::fs::read_dir(&backups)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names.len(), 20);
    assert!(!names.contains(&"bak-000.json".to_string()));
    assert!(names.iter().any(|name| name.starts_with("bak-1")));
    let _ = std::fs::remove_dir_all(&adapter.store_dir);
}

#[test]
fn deferred_default_save_flushes_runtime_result() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = std::env::temp_dir().join(format!(
        "octessera-host-adapter-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&temp_dir).unwrap();
    adapter.store_dir = temp_dir.clone();
    let payload = serde_json::json!({ "runtimeConfig": { "masterVolume": 73 } });
    let follow_ups = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreSaveDefault {
            payload: payload.clone(),
            mode: Some(playback_runtime::DefaultSaveMode::Deferred),
        }))
        .unwrap();
    assert!(follow_ups.is_empty());
    let entry = adapter.pending_default_save.take_now().unwrap();
    adapter
        .pending_default_save
        .schedule(entry.payload, Instant::now(), entry.request);
    let follow_ups = adapter.flush_due_default_save().unwrap();
    let [HostMessage::RuntimeResult {
        result:
            RuntimeStoreResult::Identified {
                result,
                request_id,
                revision,
            },
    }] = follow_ups.as_slice()
    else {
        panic!("expected identified deferred save result");
    };
    assert_eq!(request_id, "test-request");
    assert_eq!(*revision, None);
    assert!(matches!(
        result.as_ref(),
        RuntimeStoreResult::SaveDefaultResult {
            ok: true,
            is_auto: Some(true),
        }
    ));
    assert!(temp_dir.join("default.patch.json").is_file());
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn immediate_default_save_returns_raw_result_for_runtime_identity() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = temp_store_dir("immediate-default-save");
    adapter.store_dir = temp_dir.clone();
    let results = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreSaveDefault {
            payload: serde_json::json!({"runtimeConfig": {"masterVolume": 61}}),
            mode: None,
        }))
        .unwrap();
    assert!(matches!(
        results.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SaveDefaultResult {
                ok: true,
                is_auto: None,
            }
        }]
    ));
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn failed_system_save_reports_storage_failure_with_operation_identity() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = temp_store_dir("system-save-failure");
    let system_path = temp_dir.join("system.json");
    std::fs::create_dir(&system_path).unwrap();
    let old_path = system_path.join("old-bytes");
    std::fs::write(&old_path, b"keep me").unwrap();
    adapter.store_dir = temp_dir.clone();

    let result = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreSaveSystem {
            payload: serde_json::json!({ "deviceName": "Octessera" }),
        }))
        .unwrap();
    assert!(matches!(result.as_slice(), [HostMessage::RuntimeResult {
        result: RuntimeStoreResult::Identified { request_id, result, .. }
    }] if request_id == "test-request"
        && matches!(result.as_ref(), RuntimeStoreResult::RuntimeFailure { error }
            if error.domain == playback_runtime::RuntimeErrorDomain::Storage
                && error.operation == playback_runtime::RuntimeOperation::StoreSaveSystem)));
    assert_eq!(std::fs::read(old_path).unwrap(), b"keep me");
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn pending_default_save_flushes_immediately_on_shutdown() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = std::env::temp_dir().join(format!(
        "octessera-host-adapter-shutdown-default-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&temp_dir).unwrap();
    adapter.store_dir = temp_dir.clone();
    let payload = serde_json::json!({ "runtimeConfig": { "layers": [{ "name": "life" }] } });
    adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreSaveDefault {
            payload: payload.clone(),
            mode: Some(playback_runtime::DefaultSaveMode::Deferred),
        }))
        .unwrap();

    adapter.flush_pending_default_save_now().unwrap();

    let saved = std::fs::read_to_string(temp_dir.join("default.patch.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
        payload
    );
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn failed_deferred_default_save_retains_pending_payload_for_retry() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = temp_store_dir("retry-default-save");
    let blocker = temp_dir.join("not-a-directory");
    std::fs::write(&blocker, "blocker").unwrap();
    adapter.store_dir = blocker;
    adapter.pending_default_save.schedule(
        serde_json::json!({ "masterVolume": 72 }),
        Instant::now(),
        platform_request(RuntimePlatformEffect::StoreSaveDefault {
            payload: serde_json::json!({ "masterVolume": 72 }),
            mode: Some(playback_runtime::DefaultSaveMode::Deferred),
        }),
    );

    assert!(adapter.flush_due_default_save().is_err());
    assert!(adapter.pending_default_save.is_pending());
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn malformed_default_load_returns_identified_storage_failure_without_mutation() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = temp_store_dir("bad-default-load");
    let system_payload = serde_json::json!({ "deviceName": "unchanged" });
    std::fs::write(
        temp_dir.join("system.json"),
        serde_json::to_vec(&system_payload).unwrap(),
    )
    .unwrap();
    std::fs::write(
        temp_dir.join("default.patch.json"),
        r#"{"kind":"octessera.patch"}"#,
    )
    .unwrap();
    std::fs::write(
        temp_dir.join("default.json"),
        r#"{"legacy":"must not load"}"#,
    )
    .unwrap();
    adapter.store_dir = temp_dir.clone();
    std::fs::write(temp_dir.join("default.patch.json"), "not json").unwrap();
    let request = playback_runtime::RuntimePlatformRequest::new(
        RuntimePlatformEffect::StoreLoadDefault,
        "default-load-identified".into(),
        Some(23),
    );

    let follow_ups = adapter.handle_platform_effect(&request).unwrap();
    assert!(matches!(
        follow_ups.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified {
                request_id,
                revision: Some(23),
                result,
            }
        }] if request_id == "default-load-identified"
            && matches!(
                result.as_ref(),
                RuntimeStoreResult::RuntimeFailure { error }
                    if error.domain == playback_runtime::RuntimeErrorDomain::Storage
                        && error.code == playback_runtime::RuntimeErrorCode::OperationFailed
                        && error.operation == playback_runtime::RuntimeOperation::StoreLoadDefault
                        && error.message.as_deref().is_some_and(|message| message.starts_with("Default load failed:"))
            )
    ));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(temp_dir.join("system.json")).unwrap()
        )
        .unwrap(),
        system_payload
    );
    assert!(!adapter.pending_default_save.is_pending());
    assert_eq!(
        std::fs::read_to_string(temp_dir.join("default.json")).unwrap(),
        r#"{"legacy":"must not load"}"#
    );
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn recovery_save_effect_writes_recovery_save_file() {
    let (mut adapter, _) = test_adapter();
    adapter.store_dir = temp_store_dir("recovery-save");
    let payload = serde_json::json!({ "runtimeConfig": { "masterVolume": 64 } });

    let follow_ups = adapter
        .handle_platform_effect(&platform_request(
            RuntimePlatformEffect::StoreSaveRecovery {
                payload: payload.clone(),
            },
        ))
        .unwrap();

    assert!(matches!(
        follow_ups.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SaveRecoveryResult { ok: true }
        }]
    ));
    let saved =
        std::fs::read_to_string(adapter.store_dir.join("recovery-save.patch.json")).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
        payload
    );
    let _ = std::fs::remove_dir_all(&adapter.store_dir);
}

/// Two menu edits within the host's two-second hold, then exit: the second waits in the runner
/// behind the first, which the host holds, and the exit writes the second, not the first.
#[test]
fn exit_writes_the_last_edit_a_held_default_save_kept_waiting() {
    use playback_runtime::{NativeRunner, NativeRunnerConfig, PlaybackRuntime, RuntimeConfig};
    let (mut adapter, _) = test_adapter();
    let temp_dir = temp_store_dir("exit-held-default-save");
    adapter.store_dir = temp_dir.clone();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.test_config_payload();
    payload["runtimeConfig"]["autoSaveDefault"] = serde_json::json!(true);
    runner.apply_config_payload(payload).unwrap();
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    for _ in 0..2 {
        runner.test_turn_menu_key("mixer.buses.0.slot1.type", 1);
        let messages = runner.flush_pending_deferred_work_now().unwrap();
        playback
            .dispatch_runner_messages(messages, &mut runner, &mut adapter)
            .unwrap();
    }

    adapter
        .write_held_default_save(&mut playback, &mut runner)
        .unwrap();
    adapter.finish_for_exit().unwrap();

    let saved = std::fs::read_to_string(temp_dir.join("default.patch.json")).unwrap();
    let now = playback_runtime::split_local_system_patch_documents(&runner.test_config_payload())
        .unwrap()
        .patch;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
        now
    );
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn exit_writes_the_last_edit_after_the_held_default_save_failed() {
    use playback_runtime::{NativeRunner, NativeRunnerConfig, PlaybackRuntime, RuntimeConfig};
    let (mut adapter, _) = test_adapter();
    let temp_dir = temp_store_dir("exit-held-default-save-failed");
    adapter.store_dir = temp_dir.clone();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.test_config_payload();
    payload["runtimeConfig"]["autoSaveDefault"] = serde_json::json!(true);
    runner.apply_config_payload(payload).unwrap();
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    for _ in 0..2 {
        runner.test_turn_menu_key("mixer.buses.0.slot1.type", 1);
        let messages = runner.flush_pending_deferred_work_now().unwrap();
        playback
            .dispatch_runner_messages(messages, &mut runner, &mut adapter)
            .unwrap();
    }

    adapter.store_dir = temp_dir.join("missing").join("store");
    std::fs::write(temp_dir.join("missing"), b"not a directory").unwrap();
    adapter
        .write_held_default_save(&mut playback, &mut runner)
        .unwrap();
    std::fs::remove_file(temp_dir.join("missing")).unwrap();
    adapter.store_dir = temp_dir.clone();
    adapter.finish_for_exit().unwrap();

    let saved = std::fs::read_to_string(temp_dir.join("default.patch.json")).unwrap();
    let now = playback_runtime::split_local_system_patch_documents(&runner.test_config_payload())
        .unwrap()
        .patch;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&saved).unwrap(),
        now
    );
    let _ = std::fs::remove_dir_all(temp_dir);
}
