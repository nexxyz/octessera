use playback_runtime::{split_system_patch_documents, SystemPatchDocuments};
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

/// How long a test waits on the store worker before calling it hung. The worker runs at nice 10 on
/// Linux, so a loaded machine can hold a job off for seconds; this bound is not a timing budget.
pub(crate) const STORE_WORKER_HANG_GUARD: std::time::Duration = std::time::Duration::from_secs(60);

/// Returns once the store worker has finished every job queued so far, with their results ready to
/// drain. A test that filled the job queue gets its barrier in as soon as the worker makes room.
pub(crate) fn wait_for_store_worker(service: &crate::platform_service::PiPlatformService) {
    let hung_at = std::time::Instant::now() + STORE_WORKER_HANG_GUARD;
    loop {
        match service.wait_for_queued_jobs(STORE_WORKER_HANG_GUARD) {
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
