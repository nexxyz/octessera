use crate::test_hang_guard::TEST_HANG_GUARD;
use playback_runtime::{
    split_system_patch_documents, NativeConfigSnapshot, NativeManualSaveRequest, NativeRunner,
    NativeRunnerConfig, NativeStoreRequest, PlaybackRuntime, PresetSaveMode, RuntimeConfig,
    RuntimeOperation, SystemPatchDocuments,
};
use serde_json::Value;
use std::path::Path;

pub(crate) fn write_pair(store_dir: &Path, full_config: &Value) -> SystemPatchDocuments {
    let documents = split_system_patch_documents(full_config).unwrap();
    std::fs::create_dir_all(store_dir).unwrap();
    std::fs::write(
        store_dir.join("system.json"),
        serde_json::to_vec(&documents.system).unwrap(),
    )
    .unwrap();
    std::fs::write(
        store_dir.join("default.patch.json"),
        serde_json::to_vec(&documents.patch).unwrap(),
    )
    .unwrap();
    documents
}

/// Returns once the store worker has finished every job queued so far, with their results ready to
/// drain. A test that filled the job queue gets its barrier in as soon as the worker makes room.
pub(crate) fn wait_for_store_worker(service: &crate::platform_service::PiPlatformService) {
    let hung_at = std::time::Instant::now() + TEST_HANG_GUARD;
    loop {
        match service.wait_for_queued_jobs(TEST_HANG_GUARD) {
            Ok(()) => return,
            Err(error)
                if error.contains("queue is full") && std::time::Instant::now() < hung_at =>
            {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            Err(error) => panic!("store worker did not finish its queue: {error}"),
        }
    }
}

/// Snapshots of a runner playing the factory patch at `bpm`, as many as asked for.
pub(crate) fn patch_snapshots<const N: usize>(bpm: u32) -> [NativeConfigSnapshot; N] {
    let mut full = crate::user_data_archive::canonical_defaults();
    full["runtimeConfig"]["transport"]["bpm"] = serde_json::json!(bpm);
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(full).unwrap();
    std::array::from_fn(|_| runner.capture_config_snapshot())
}

/// Queues a default save of the factory patch at `bpm`; the patch it writes.
pub(crate) fn queue_default_save(
    service: &crate::platform_service::PiPlatformService,
    bpm: u32,
) -> (NativeStoreRequest, Value) {
    let [saved, expected] = patch_snapshots(bpm);
    let request = PlaybackRuntime::new(RuntimeConfig::default())
        .next_native_store_request(RuntimeOperation::StoreSaveDefault, saved.revision());
    service
        .enqueue_native_default(request.clone(), saved)
        .unwrap();
    (request, expected.into_local_patch_payload().unwrap())
}

/// Queues a save of the factory patch at `bpm` as preset `name`; the patch it writes.
pub(crate) fn queue_preset_save(
    service: &crate::platform_service::PiPlatformService,
    name: &str,
    bpm: u32,
) -> (NativeStoreRequest, Value) {
    let [saved, expected] = patch_snapshots(bpm);
    let request = PlaybackRuntime::new(RuntimeConfig::default())
        .next_native_store_request(RuntimeOperation::StoreSavePreset, saved.revision())
        .with_preset_name(name.into());
    let write = crate::platform_service::platform_native_persistence::NativePresetWrite {
        request: request.clone(),
        manual: NativeManualSaveRequest::Preset {
            name: name.into(),
            mode: Some(PresetSaveMode::Overwrite),
            rename_from: None,
        },
    };
    service.enqueue_native_preset(write, saved).unwrap();
    (request, expected.into_portable_patch_payload().unwrap())
}
