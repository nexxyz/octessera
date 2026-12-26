use super::{
    factory_documents, factory_store_dir, platform_request, take, temp_store_dir, test_adapter,
};
use crate::desktop_platform_service::shape_service_result;
use playback_runtime::{
    HostAdapter, HostMessage, RuntimeErrorCode, RuntimePlatformEffect, RuntimeStoreResult,
};
use std::sync::mpsc;
use std::time::Instant;

#[test]
fn system_load_and_save_leave_pending_patch_save_intact() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = factory_store_dir("system-store");
    adapter.store_dir = temp_dir.clone();
    let (platform_service_tx, platform_service_rx) = mpsc::sync_channel(32);
    adapter.platform_service_tx = platform_service_tx;
    let system_payload = factory_documents().system;
    adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreSaveDefault {
            payload: take(3),
            mode: Some(playback_runtime::DefaultSaveMode::Deferred),
        }))
        .unwrap();

    let saved = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreSaveSystem {
            payload: system_payload.clone(),
        }))
        .unwrap();
    assert!(saved.is_empty());
    let completion = shape_service_result(platform_service_rx.try_recv().unwrap());
    assert!(matches!(
        completion.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, .. }
        }] if matches!(result.as_ref(), RuntimeStoreResult::SaveSystemResult { ok: true })
    ));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(temp_dir.join("system.json")).unwrap()
        )
        .unwrap(),
        system_payload
    );
    assert!(adapter.pending_default_save.is_pending());

    let loaded = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreLoadSystem))
        .unwrap();
    assert!(matches!(
        loaded.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, .. }
        }] if matches!(result.as_ref(), RuntimeStoreResult::LoadSystemResult { payload: Some(payload) } if payload == &system_payload)
    ));
    assert!(adapter.pending_default_save.is_pending());
    let entry = adapter.pending_default_save.take_now().unwrap();
    adapter
        .pending_default_save
        .schedule(entry.payload, Instant::now(), entry.request);
    adapter.flush_due_default_save().unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(temp_dir.join("default.patch.json")).unwrap()
        )
        .unwrap(),
        take(3)
    );
    assert!(!temp_dir.join("default.json").exists());
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn malformed_system_load_returns_identified_storage_failure() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = temp_store_dir("system-load");
    adapter.store_dir = temp_dir.clone();
    let missing = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreLoadSystem))
        .unwrap();
    assert!(matches!(
        missing.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, .. }
        }] if matches!(result.as_ref(), RuntimeStoreResult::LoadSystemResult { payload: None })
    ));
    std::fs::write(temp_dir.join("system.json"), "not json").unwrap();

    let malformed = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreLoadSystem))
        .unwrap();

    assert!(matches!(
        malformed.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, .. }
        }] if matches!(result.as_ref(), RuntimeStoreResult::RuntimeFailure { error }
            if error.domain == playback_runtime::RuntimeErrorDomain::Storage
                && error.operation == playback_runtime::RuntimeOperation::StoreLoadSystem)
    ));
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn backup_and_recovery_write_only_patch_files() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = factory_store_dir("system-apply-recovery");
    adapter.store_dir = temp_dir.clone();
    let patch = take(4);

    adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreSaveBackup {
            payload: patch.clone(),
        }))
        .unwrap();
    adapter
        .handle_platform_effect(&platform_request(
            RuntimePlatformEffect::StoreSaveRecovery {
                payload: patch.clone(),
            },
        ))
        .unwrap();
    let backup = std::fs::read_dir(temp_dir.join("backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(backup).unwrap()).unwrap(),
        patch
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(temp_dir.join("recovery-save.json")).unwrap()
        )
        .unwrap(),
        patch
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(temp_dir.join("system.json")).unwrap()
        )
        .unwrap(),
        factory_documents().system
    );
    let _ = std::fs::remove_dir_all(temp_dir);
}

#[test]
fn factory_system_reset_keeps_the_old_system_file_beside_the_factory_one() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = temp_store_dir("system-reset");
    adapter.store_dir = temp_dir.clone();
    let old_system = serde_json::json!({ "deviceName": "mine" });
    std::fs::write(
        temp_dir.join("system.json"),
        serde_json::to_vec(&old_system).unwrap(),
    )
    .unwrap();
    let factory = crate::store_startup::factory_system_document().unwrap();
    let (output_request_tx, output_request_rx) = mpsc::channel();
    adapter.audio.output_request_tx = output_request_tx;
    let pick_path = temp_dir.join(crate::audio_thread::PICK_FILE);
    std::fs::write(&pick_path, "\"USB DAC\"").unwrap();

    let reset = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreResetSystem))
        .unwrap();
    assert_eq!(
        output_request_rx.try_recv(),
        Ok(crate::audio_thread::OutputRequest::ForgetPick)
    );
    assert_eq!(std::fs::read_to_string(pick_path).unwrap().trim(), "null");

    assert!(matches!(
        reset.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, .. }
        }] if matches!(result.as_ref(), RuntimeStoreResult::LoadSystemResult { payload: Some(payload) } if payload == &factory)
    ));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(temp_dir.join("system.json")).unwrap()
        )
        .unwrap(),
        factory
    );
    let kept = std::fs::read_dir(&temp_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("system.json.pre-reset-"))
        .collect::<Vec<_>>();
    assert_eq!(kept.len(), 1);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(temp_dir.join(&kept[0])).unwrap()
        )
        .unwrap(),
        old_system
    );
}

/// Like the boards, a held default save meets the System check when it is written, not when it
/// is asked for: a patch that doesn't fit is dropped as invalid data, and one whose System is
/// gone by then is not written and is held for another try.
#[test]
fn a_held_default_save_is_checked_against_the_system_when_written() {
    let (mut adapter, _) = test_adapter();
    let temp_dir = factory_store_dir("held-default-check");
    adapter.store_dir = temp_dir.clone();
    let mut misfit = take(4);
    misfit["runtimeConfig"]["fromTheFuture"] = serde_json::json!(true);
    let deferred = |payload: serde_json::Value| {
        platform_request(RuntimePlatformEffect::StoreSaveDefault {
            payload,
            mode: Some(playback_runtime::DefaultSaveMode::Deferred),
        })
    };
    let due_now = |adapter: &mut crate::host_adapter::DesktopPlaybackHostAdapter| {
        let entry = adapter.pending_default_save.take_now().unwrap();
        adapter
            .pending_default_save
            .schedule(entry.payload, Instant::now(), entry.request);
    };

    assert!(adapter
        .handle_platform_effect(&deferred(misfit))
        .unwrap()
        .is_empty());
    due_now(&mut adapter);
    let refused = adapter.flush_due_default_save().unwrap();
    assert!(matches!(
        refused.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, .. }
        }] if matches!(result.as_ref(), RuntimeStoreResult::RuntimeFailure { error }
            if error.code == RuntimeErrorCode::InvalidPayload)
    ));
    assert!(!adapter.pending_default_save.is_pending());

    adapter.handle_platform_effect(&deferred(take(5))).unwrap();
    std::fs::remove_file(temp_dir.join("system.json")).unwrap();
    due_now(&mut adapter);
    assert!(adapter.flush_due_default_save().is_err());
    assert!(adapter.pending_default_save.is_pending());
    assert!(!temp_dir.join("default.patch.json").exists());
    let _ = std::fs::remove_dir_all(temp_dir);
}

/// Without a readable System no patch is written, as on the boards: a storage failure, not
/// invalid data.
#[test]
fn a_preset_save_without_a_readable_system_is_a_storage_failure() {
    let (mut adapter, _) = test_adapter();
    adapter.store_dir = temp_store_dir("preset-without-system");

    let results = adapter
        .handle_platform_effect(&platform_request(RuntimePlatformEffect::StoreSavePreset {
            name: "Song".into(),
            payload: take(6),
            mode: None,
            revision: 0,
        }))
        .unwrap();

    assert!(matches!(
        results.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { result, .. }
        }] if matches!(result.as_ref(), RuntimeStoreResult::RuntimeFailure { error }
            if error.code == RuntimeErrorCode::OperationFailed)
    ));
    assert_eq!(adapter.load_preset_payload("Song").unwrap(), None);
    let _ = std::fs::remove_dir_all(&adapter.store_dir);
}
