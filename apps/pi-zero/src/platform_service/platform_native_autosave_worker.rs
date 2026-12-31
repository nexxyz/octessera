use super::platform_native_persistence::{
    save_error, save_failure, NativeAutosaveWrite, NativeDefaultCompletion, NativeSaveError,
    PlatformResult,
};
use super::platform_service_store::{
    check_patch_before_write, default_patch_path, save_backup, save_json,
};
use crate::user_data_transfer::StoreWriteBarrier;
use playback_runtime::{HostMessage, RuntimeStoreResult};
use serde_json::Value;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub(super) fn run(
    store_dir: &Path,
    write: NativeAutosaveWrite,
    store_lock: &Mutex<()>,
    store_write_barrier: &StoreWriteBarrier,
) -> Vec<PlatformResult> {
    let NativeAutosaveWrite {
        default,
        backup,
        snapshot,
        generation,
    } = write;
    let written = write_store(store_lock, store_write_barrier, generation, || {
        let payload = snapshot.into_local_patch_payload().map_err(save_error)?;
        let default = default.is_some().then(|| save_default(store_dir, &payload));
        let backup = backup.is_some().then(|| {
            check_patch_before_write(store_dir, &payload)?;
            save_backup(store_dir, &payload).map_err(save_error)
        });
        Ok((default, backup))
    });
    let (default_saved, backup_saved) = match written {
        Ok(saved) => saved,
        Err(error) => (Some(Err(error.clone())), Some(Err(error))),
    };
    let default = default.zip(default_saved).map(|(request, saved)| {
        PlatformResult::NativeDefaultCompletion(NativeDefaultCompletion {
            request,
            is_auto: Some(true),
            saved,
        })
    });
    let backup = backup.zip(backup_saved).map(|(request, saved)| {
        PlatformResult::Legacy(match saved {
            Ok(()) => HostMessage::RuntimeResult {
                result: RuntimeStoreResult::SaveBackupResult { ok: true }
                    .with_identity(request.request_id().into(), Some(request.revision())),
            },
            Err((code, message)) => save_failure(&request, code, message),
        })
    });
    default.into_iter().chain(backup).collect()
}

/// Runs `write` under the store lock, unless a restore was confirmed since the save was queued.
pub(super) fn write_store<T>(
    store_lock: &Mutex<()>,
    store_write_barrier: &StoreWriteBarrier,
    generation: u64,
    write: impl FnOnce() -> Result<T, NativeSaveError>,
) -> Result<T, NativeSaveError> {
    let _guard = store_lock
        .lock()
        .map_err(|_| save_error("pi store is unavailable".into()))?;
    if generation != store_write_barrier.current_generation() || store_write_barrier.is_blocked() {
        return Err(save_error(
            "store write cancelled because restore was confirmed".into(),
        ));
    }
    write()
}

/// Writes the default patch and returns its header.
pub(super) fn save_default(
    store_dir: &Path,
    payload: &Value,
) -> Result<Arc<Value>, NativeSaveError> {
    check_patch_before_write(store_dir, payload)?;
    save_json(&default_patch_path(store_dir), payload).map_err(save_error)?;
    Ok(Arc::new(playback_runtime::saved_patch_header(payload)))
}
