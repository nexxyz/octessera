use super::*;
use playback_runtime::{
    HostAdapter, RuntimeOperation, RuntimePlatformEffect, RuntimePlatformRequest,
    RuntimeStoreResult,
};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

fn adapter(label: &str) -> (PiHostAdapter, PathBuf) {
    let root =
        crate::test_temp_dir::unique_temp_path(&format!("octessera-pi-system-store-{label}"));
    #[cfg(board_not_orange)]
    let adapter = PiHostAdapter::new(
        None,
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
        crate::usb_config::UsbAudioOut::Jack,
    );
    #[cfg(board_orange)]
    let adapter = PiHostAdapter::with_directories(
        crate::audio::test_service().0,
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
    )
    .unwrap();
    (adapter, root)
}

fn request(effect: RuntimePlatformEffect) -> RuntimePlatformRequest {
    RuntimePlatformRequest::new(effect, "system-test".into(), Some(1))
}

#[test]
fn system_store_is_separate_and_does_not_cancel_queued_default_write() {
    let (mut adapter, root) = adapter("separate");
    let store = root.join("store");
    std::fs::create_dir_all(&store).unwrap();
    let mut prior_full = crate::user_data_archive::canonical_defaults();
    prior_full["runtimeConfig"]["transport"]["bpm"] = json!(100);
    let prior_documents = playback_runtime::split_system_patch_documents(&prior_full).unwrap();
    std::fs::write(
        store.join("system.json"),
        serde_json::to_vec(&prior_documents.system).unwrap(),
    )
    .unwrap();
    std::fs::write(
        store.join("default.patch.json"),
        serde_json::to_vec(&prior_documents.patch).unwrap(),
    )
    .unwrap();
    let mut system = prior_documents.system.clone();
    system["runtimeConfig"]["screenSleepSeconds"] = json!(45);
    let mut next_full = prior_full;
    next_full["runtimeConfig"]["transport"]["bpm"] = json!(140);
    let default_payload = playback_runtime::split_system_patch_documents(&next_full)
        .unwrap()
        .patch;

    assert!(adapter
        .handle_platform_effect(&request(RuntimePlatformEffect::StoreSaveSystem {
            payload: system.clone(),
        }))
        .unwrap()
        .is_empty());
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);
    let completions = adapter.core.platform_service.drain_results(4);
    assert!(matches!(
        completions.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { request_id, result, revision: Some(1) }
        }] if request_id == "system-test"
            && matches!(result.as_ref(), RuntimeStoreResult::SaveSystemResult { ok: true })
    ));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(store.join("system.json")).unwrap()
        )
        .unwrap(),
        system
    );
    assert_eq!(
        crate::platform_service::load_json(&store.join("default.patch.json")).unwrap(),
        Some(prior_documents.patch)
    );

    assert!(adapter
        .handle_platform_effect(&request(RuntimePlatformEffect::StoreSaveDefault {
            payload: default_payload.clone(),
            mode: None,
        }))
        .unwrap()
        .is_empty());
    let loaded = adapter
        .handle_platform_effect(&request(RuntimePlatformEffect::StoreLoadSystem))
        .unwrap();
    assert!(matches!(
        loaded.as_slice(),
        [HostMessage::RuntimeResult { result: RuntimeStoreResult::LoadSystemResult { payload: Some(value) } }] if value == &system
    ));
    assert!(adapter.power_request.is_none());

    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);
    let saved_default: serde_json::Value =
        serde_json::from_slice(&std::fs::read(store.join("default.patch.json")).unwrap()).unwrap();
    assert_eq!(saved_default, default_payload);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(store.join("system.json")).unwrap()
        )
        .unwrap(),
        system
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn system_save_is_rejected_while_restore_blocks_store_writes() {
    let (mut adapter, root) = adapter("blocked");
    let path = root.join("store/system.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let prior = br#"{"before":true}"#;
    std::fs::write(&path, prior).unwrap();
    adapter
        .core
        .platform_service
        .invalidate_store_writes_for_test();

    let result = adapter
        .handle_platform_effect(&request(RuntimePlatformEffect::StoreSaveSystem {
            payload: json!({"after": true}),
        }))
        .unwrap();

    assert!(matches!(
        result.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::RuntimeFailure { .. }
        }]
    ));
    assert_eq!(std::fs::read(path).unwrap(), prior);
    assert!(adapter.power_request.is_none());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn system_save_reports_identified_queue_full_failure() {
    let (mut adapter, root) = adapter("queue-full");
    let (entered_tx, entered_rx) = std::sync::mpsc::sync_channel(1);
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    adapter
        .core
        .platform_service
        .enqueue(crate::platform_service::PlatformJob::new(
            request(RuntimePlatformEffect::SystemInfoRequest),
            crate::platform_service::PlatformJobKind::TestGate {
                entered: entered_tx,
                release: release_rx,
            },
        ))
        .unwrap();
    entered_rx
        .recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD)
        .expect("store gate entered");
    for index in 0..32 {
        adapter
            .core
            .platform_service
            .enqueue(crate::platform_service::PlatformJob::new(
                RuntimePlatformRequest::new(
                    RuntimePlatformEffect::SystemInfoRequest,
                    format!("fill-{index}"),
                    None,
                ),
                crate::platform_service::PlatformJobKind::SystemInfo,
            ))
            .unwrap();
    }
    let failed = adapter
        .handle_platform_effect(&RuntimePlatformRequest::new(
            RuntimePlatformEffect::StoreSaveSystem {
                payload: serde_json::json!({"after": true}),
            },
            "queue-full-system".into(),
            Some(4),
        ))
        .unwrap();
    assert!(matches!(
        failed.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::RuntimeFailure { error }
        }] if error.operation == RuntimeOperation::StoreSaveSystem
            && error.request_id.as_deref() == Some("queue-full-system")
    ));
    release_tx.send(()).unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn missing_and_corrupt_system_store_are_not_replaced_with_default() {
    let (mut adapter, root) = adapter("errors");
    let store = root.join("store");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("default.json"), br#"{"legacy":true}"#).unwrap();

    let missing = adapter
        .handle_platform_effect(&request(RuntimePlatformEffect::StoreLoadSystem))
        .unwrap();
    assert!(matches!(
        missing.as_slice(),
        [HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadSystemResult { payload: None }
        }]
    ));
    std::fs::write(store.join("system.json"), b"{").unwrap();
    let corrupt = adapter
        .handle_platform_effect(&request(RuntimePlatformEffect::StoreLoadSystem))
        .unwrap();
    let [HostMessage::RuntimeResult {
        result: RuntimeStoreResult::RuntimeFailure { error },
    }] = corrupt.as_slice()
    else {
        panic!("expected identified system load failure");
    };
    assert_eq!(error.operation, RuntimeOperation::StoreLoadSystem);
    assert_eq!(error.request_id.as_deref(), Some("system-test"));
    assert!(adapter.power_request.is_none());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn factory_system_reset_keeps_the_old_system_file_and_leaves_the_patch_alone() {
    let (mut adapter, root) = adapter("factory-system");
    let store = root.join("store");
    std::fs::create_dir_all(&store).unwrap();
    let mut full = crate::user_data_archive::canonical_defaults();
    full["runtimeConfig"]["screenSleepSeconds"] = json!(45);
    crate::pi_store_test_support::write_pair(&store, &full);
    let old_system = std::fs::read(store.join("system.json")).unwrap();
    let patch = std::fs::read(store.join("default.patch.json")).unwrap();
    let factory = crate::store_fault::recovery::factory_documents().unwrap();

    let messages = adapter
        .handle_platform_effect(&request(RuntimePlatformEffect::StoreResetSystem))
        .unwrap();

    let [HostMessage::RuntimeResult { result }] = messages.as_slice() else {
        panic!("expected one result, got {messages:?}");
    };
    let RuntimeStoreResult::LoadSystemResult { payload } = result else {
        panic!("expected a system document, got {result:?}");
    };
    assert_eq!(payload.as_ref(), Some(&factory.system));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(
            &std::fs::read(store.join("system.json")).unwrap()
        )
        .unwrap(),
        factory.system
    );
    let kept = std::fs::read_dir(&store)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("system.json.pre-reset-"))
        .collect::<Vec<_>>();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read(store.join(&kept[0])).unwrap(), old_system);
    assert_eq!(
        std::fs::read(store.join("default.patch.json")).unwrap(),
        patch
    );
}

#[test]
fn the_shown_sd_repair_is_kept_in_the_runtime_owned_store_folder() {
    let (adapter, root) = adapter("sd-repair-shown");
    assert_eq!(
        adapter.sd_card_watch.repair_shown_path(),
        root.join("store/sd-card-repair-shown")
    );
    let _ = std::fs::remove_dir_all(root);
}

/// A USB SD2 transfer start while a shutdown is pending is refused before anything is
/// silenced, with the start's request id, so the transfer screen closes and a sample
/// preview's mark plays on.
#[test]
fn sd2_start_is_refused_while_a_shutdown_is_pending() {
    let (mut adapter, root) = adapter("sd2-shutdown");
    adapter.power_request = Some(PowerRequest::Shutdown);
    let start = request(RuntimePlatformEffect::UsbSdTransferStart);
    let result = adapter.handle_platform_effect(&start).unwrap();
    assert!(
        matches!(
            result.as_slice(),
            [HostMessage::RuntimeResult {
                result: RuntimeStoreResult::RuntimeFailure { error }
            }] if error.code == playback_runtime::RuntimeErrorCode::Unavailable
                && error.request_id == Some(start.request_id.clone())
        ),
        "{result:?}"
    );
    let _ = std::fs::remove_dir_all(root);
}
