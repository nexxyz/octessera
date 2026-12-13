use super::*;

#[test]
fn system_info_job_returns_identified_typed_result() {
    let job = PlatformJob::new(
        RuntimePlatformRequest::new(
            playback_runtime::RuntimePlatformEffect::SystemInfoRequest,
            "system-info-test".into(),
            Some(7),
        ),
        PlatformJobKind::SystemInfo,
    );
    let update_executor = device_update::production_executor();
    let result = handle_job(
        Path::new("."),
        Path::new("."),
        job,
        update_executor.as_ref(),
    );
    assert!(matches!(
        result,
        RuntimeStoreResult::Identified { result, request_id, revision }
            if request_id == "system-info-test"
                && revision == Some(7)
                && matches!(*result, RuntimeStoreResult::SystemInfoResult { .. })
    ));
}

#[test]
fn a_failed_job_answers_with_the_requests_id_and_revision() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-platform-failure-identity");
    let store = root.join("store");
    let path = super::super::platform_service_store::preset_patch_path(&store, "taken").unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{}").unwrap();
    let update_executor = device_update::production_executor();
    let result = handle_job(
        &store,
        &root,
        PlatformJob::new(
            RuntimePlatformRequest::new(
                playback_runtime::RuntimePlatformEffect::StoreSavePreset {
                    name: "taken".into(),
                    payload: serde_json::json!({}),
                    mode: None,
                    revision: 9,
                },
                "save-taken".into(),
                Some(9),
            ),
            PlatformJobKind::SavePreset {
                name: "taken".into(),
                payload: serde_json::json!({}),
                overwrite: false,
            },
        ),
        update_executor.as_ref(),
    );

    let RuntimeStoreResult::Identified {
        result,
        request_id,
        revision,
    } = result
    else {
        panic!("expected an identified failure, got {result:?}");
    };
    assert_eq!((request_id.as_str(), revision), ("save-taken", Some(9)));
    let RuntimeStoreResult::RuntimeFailure { error } = *result else {
        panic!("expected a runtime failure, got {result:?}");
    };
    assert_eq!(error.request_id.as_deref(), Some("save-taken"));
    assert_eq!(error.revision, Some(9));
    assert_eq!(
        error.operation,
        playback_runtime::RuntimeOperation::StoreSavePreset
    );
    assert_eq!(error.preset_name.as_deref(), Some("taken"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_preset_save_job_refuses_to_overwrite_unless_told_to() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-platform-save-overwrite");
    let store = root.join("store");
    let path = super::super::platform_service_store::preset_patch_path(&store, "taken").unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"{\"kept\": true}").unwrap();
    let update_executor = device_update::production_executor();
    let save = |overwrite| {
        handle_job(
            &store,
            &root,
            PlatformJob::new(
                RuntimePlatformRequest::new(
                    playback_runtime::RuntimePlatformEffect::StoreListPresets,
                    "save".into(),
                    None,
                ),
                PlatformJobKind::SavePreset {
                    name: "taken".into(),
                    payload: serde_json::json!({}),
                    overwrite,
                },
            ),
            update_executor.as_ref(),
        )
    };

    let refused = format!("{:?}", save(false));
    assert!(refused.contains("preset already exists"), "{refused}");
    assert_eq!(std::fs::read(&path).unwrap(), b"{\"kept\": true}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn system_info_does_not_wait_for_store_lock() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-platform-system-info-lock");
    let service = PiPlatformService::new(root.join("store"), root.join("samples"));
    let store_lock = Arc::clone(&service.store_lock);
    let poison = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _guard = store_lock.lock().unwrap();
        panic!("poison the store lock for the bypass test");
    }));
    assert!(poison.is_err());
    assert!(service.store_lock.is_poisoned());
    service
        .enqueue(PlatformJob::new(
            RuntimePlatformRequest::new(
                playback_runtime::RuntimePlatformEffect::SystemInfoRequest,
                "system-info-unblocked".into(),
                None,
            ),
            PlatformJobKind::SystemInfo,
        ))
        .unwrap();
    let deadline = std::time::Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    let mut found = false;
    while !found && std::time::Instant::now() < deadline {
        found = service.drain_results(4).into_iter().any(|message| {
            matches!(
                message,
                HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::Identified { request_id, result, .. }
                } if request_id == "system-info-unblocked"
                    && matches!(result.as_ref(), RuntimeStoreResult::SystemInfoResult { .. })
            )
        });
        if !found {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let _ = std::fs::remove_dir_all(root);
    assert!(
        found,
        "SystemInfo must return typed data with the store lock poisoned"
    );
}

struct HeldUpdate {
    release: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl device_update::UpdateExecutor for HeldUpdate {
    fn output(
        &self,
        _command: &mut std::process::Command,
    ) -> std::io::Result<std::process::Output> {
        let _ = self.release.lock().unwrap().recv();
        Err(std::io::Error::other("held update released"))
    }
}

#[test]
fn a_running_update_does_not_hold_back_store_jobs() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-platform-update-lane");
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let service = PiPlatformService::new_with_update_executor(
        root.join("store"),
        root.join("samples"),
        Arc::new(HeldUpdate {
            release: Mutex::new(release_rx),
        }),
    );
    let request = |effect, id: &str| RuntimePlatformRequest::new(effect, id.into(), None);
    service
        .enqueue(PlatformJob::new(
            request(
                playback_runtime::RuntimePlatformEffect::UpdateCheck,
                "held-update",
            ),
            PlatformJobKind::UpdateCheck,
        ))
        .unwrap();
    let (completed_tx, completed_rx) = crate::runtime_handoff::bounded(1);
    service
        .enqueue(PlatformJob::new(
            request(
                playback_runtime::RuntimePlatformEffect::SystemInfoRequest,
                "after-update",
            ),
            PlatformJobKind::QueueBarrier {
                completed: completed_tx,
            },
        ))
        .unwrap();
    completed_rx
        .recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD)
        .expect("store job waited behind the update");

    release_tx.send(()).unwrap();
    let deadline = std::time::Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    let mut found = false;
    while !found && std::time::Instant::now() < deadline {
        found = service.drain_results(4).into_iter().any(|message| {
            matches!(
                message,
                HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::Identified { request_id, result, .. }
                } if request_id == "held-update"
                    && matches!(result.as_ref(), RuntimeStoreResult::DeviceUpdateStatus { ok: false, .. })
            )
        });
        if !found {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let _ = std::fs::remove_dir_all(root);
    assert!(found, "the update result must still arrive");
}

fn wait_for_update_status(service: &PiPlatformService, id: &str) -> Option<(bool, String)> {
    let deadline = std::time::Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while std::time::Instant::now() < deadline {
        for message in service.drain_results(4) {
            if let HostMessage::RuntimeResult {
                result:
                    RuntimeStoreResult::Identified {
                        request_id, result, ..
                    },
            } = message
            {
                if let RuntimeStoreResult::DeviceUpdateStatus { ok, message } = *result {
                    if request_id == id {
                        return Some((ok, message));
                    }
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    None
}

#[test]
fn an_update_request_while_one_runs_is_refused_and_the_worker_takes_the_next() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-platform-update-busy");
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let service = PiPlatformService::new_with_update_executor(
        root.join("store"),
        root.join("samples"),
        Arc::new(HeldUpdate {
            release: Mutex::new(release_rx),
        }),
    );
    let update = |effect, kind, id: &str| {
        service
            .enqueue(PlatformJob::new(
                RuntimePlatformRequest::new(effect, id.into(), None),
                kind,
            ))
            .unwrap();
    };
    use playback_runtime::RuntimePlatformEffect;
    update(
        RuntimePlatformEffect::UpdateCheck,
        PlatformJobKind::UpdateCheck,
        "running",
    );
    update(
        RuntimePlatformEffect::UpdateApply,
        PlatformJobKind::UpdateApply,
        "overlapping",
    );
    assert_eq!(
        wait_for_update_status(&service, "overlapping"),
        Some((false, "Updater is busy. Try again soon.".into()))
    );

    release_tx.send(()).unwrap();
    assert!(matches!(
        wait_for_update_status(&service, "running"),
        Some((false, message)) if message.contains("held update released")
    ));
    release_tx.send(()).unwrap();
    update(
        RuntimePlatformEffect::Rollback,
        PlatformJobKind::Rollback,
        "next",
    );
    let next = wait_for_update_status(&service, "next");
    let _ = std::fs::remove_dir_all(root);
    assert!(
        matches!(next, Some((false, message)) if message.contains("held update released")),
        "the next update must run once the first is done"
    );
}

#[test]
fn waiting_for_queued_jobs_hands_their_results_to_the_next_drain() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-platform-barrier-results");
    let service = PiPlatformService::new(root.join("store"), root.join("samples"));
    service
        .enqueue(PlatformJob::new(
            RuntimePlatformRequest::new(
                playback_runtime::RuntimePlatformEffect::SystemInfoRequest,
                "before-barrier".into(),
                None,
            ),
            PlatformJobKind::SystemInfo,
        ))
        .unwrap();
    service
        .wait_for_queued_jobs(crate::test_hang_guard::TEST_HANG_GUARD)
        .unwrap();
    assert!(service.results.try_recv().is_err());
    assert!(service.drain_results(4).into_iter().any(|message| matches!(
        message,
        HostMessage::RuntimeResult {
            result: RuntimeStoreResult::Identified { request_id, .. }
        } if request_id == "before-barrier"
    )));
}

#[test]
fn a_store_save_queues_while_the_worker_holds_the_store_lock() {
    let root = crate::test_temp_dir::unique_temp_path("octessera-platform-save-lock-free");
    let service = Arc::new(PiPlatformService::new(
        root.join("store"),
        root.join("samples"),
    ));
    let store_lock = service.store_lock.clone();
    let (held_tx, held_rx) = std::sync::mpsc::sync_channel(1);
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    let holder = std::thread::spawn(move || {
        let _guard = store_lock.lock().unwrap();
        held_tx.send(()).unwrap();
        let _ = release_rx.recv();
    });
    held_rx.recv().unwrap();
    let (queued_tx, queued_rx) = std::sync::mpsc::sync_channel(1);
    let saver = service.clone();
    std::thread::spawn(move || {
        let queued = saver.enqueue(PlatformJob::new(
            RuntimePlatformRequest::new(
                playback_runtime::RuntimePlatformEffect::StoreSaveDefault {
                    payload: serde_json::json!({}),
                    mode: None,
                },
                "save-while-locked".into(),
                Some(1),
            ),
            PlatformJobKind::SaveDefault {
                payload: serde_json::json!({}),
                is_auto: None,
            },
        ));
        let _ = queued_tx.send(queued);
    });

    let queued = queued_rx.recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD);

    release_tx.send(()).unwrap();
    holder.join().unwrap();
    assert_eq!(queued, Ok(Ok(())));
    let _ = std::fs::remove_dir_all(root);
}

/// A backup the System check refuses reads as invalid data, not as SD trouble, and isn't written.
#[test]
fn a_patch_the_system_check_refuses_is_invalid_data() {
    let store = crate::test_temp_dir::unique_temp_path("octessera-platform-invalid-patch");
    std::fs::create_dir_all(&store).unwrap();
    let documents = playback_runtime::split_system_patch_documents(
        &crate::user_data_archive::canonical_defaults(),
    )
    .unwrap();
    super::super::platform_service_store::save_json(&store.join("system.json"), &documents.system)
        .unwrap();
    let mut patch = documents.patch;
    patch["runtimeConfig"]["fromTheFuture"] = serde_json::json!(true);
    let update_executor = device_update::production_executor();
    let result = handle_job(
        &store,
        &store,
        PlatformJob::new(
            RuntimePlatformRequest::new(
                playback_runtime::RuntimePlatformEffect::StoreSaveBackup {
                    payload: patch.clone(),
                },
                "backup".into(),
                None,
            ),
            PlatformJobKind::SaveBackup { payload: patch },
        ),
        update_executor.as_ref(),
    );

    let RuntimeStoreResult::Identified { result, .. } = &result else {
        panic!("{result:?}");
    };
    assert!(
        matches!(
            result.as_ref(),
            RuntimeStoreResult::RuntimeFailure { error }
                if error.code == playback_runtime::RuntimeErrorCode::InvalidPayload
                    && error.operation == playback_runtime::RuntimeOperation::StoreSaveBackup
        ),
        "{result:?}"
    );
    assert!(!store.join("backups").exists());
    let _ = std::fs::remove_dir_all(store);
}
