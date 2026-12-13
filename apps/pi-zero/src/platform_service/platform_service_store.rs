use playback_runtime::RuntimeErrorCode;
use std::path::{Path, PathBuf};
pub(crate) use store_files::{
    default_patch_path, list_presets, preset_path as preset_patch_path,
    read_json_file as load_json, recovery_patch_path, write_json_atomically as save_json,
};

pub(crate) fn current_patch_path(store_dir: &Path) -> PathBuf {
    store_dir.join("current.json")
}

pub(crate) fn load_current_patch(store_dir: &Path) -> Result<Option<serde_json::Value>, String> {
    load_json(&current_patch_path(store_dir))
}

pub(crate) fn load_recovery_patch(store_dir: &Path) -> Result<Option<serde_json::Value>, String> {
    load_json(&recovery_patch_path(store_dir))
}

pub(crate) fn validate_patch_document(
    store_dir: &Path,
    patch: &serde_json::Value,
) -> Result<(), String> {
    check_patch_before_write(store_dir, patch).map_err(|(_, message)| message)
}

/// The System check before a patch is written: `InvalidPayload` when the patch doesn't fit the
/// stored System, `OperationFailed` when that System can't be read.
pub(crate) fn check_patch_before_write(
    store_dir: &Path,
    patch: &serde_json::Value,
) -> Result<(), (RuntimeErrorCode, String)> {
    let system = load_json(&store_dir.join("system.json"))
        .and_then(|system| system.ok_or_else(|| "System settings are missing".to_string()))
        .map_err(|message| (RuntimeErrorCode::OperationFailed, message))?;
    playback_runtime::compose_system_patch_documents(&system, patch)
        .map(|_| ())
        .map_err(|message| (RuntimeErrorCode::InvalidPayload, message))
}

pub(super) fn delete_preset_payload(store_dir: &Path, name: &str) -> Result<bool, String> {
    store_files::delete_preset(store_dir, name)
}

pub(crate) fn save_backup(store_dir: &Path, payload: &serde_json::Value) -> Result<(), String> {
    store_files::write_rotated_backup(&store_dir.join("backups"), payload)
}
