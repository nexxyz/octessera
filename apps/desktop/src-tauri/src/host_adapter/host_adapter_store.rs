use crate::host_adapter::DesktopPlaybackHostAdapter;
use playback_runtime::{
    HostMessage, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts, RuntimeOperation,
    RuntimePlatformRequest, RuntimeStoreResult,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use store_files::{default_patch_path, read_json_file, write_json_atomically};

const DEFERRED_DEFAULT_SAVE_MS: u64 = 2_000;

impl DesktopPlaybackHostAdapter {
    pub(super) fn save_default_payload(&self, payload: &serde_json::Value) -> Result<(), String> {
        write_json_atomically(&default_patch_path(&self.store_dir), payload)
    }

    fn presets_dir(&self) -> PathBuf {
        self.store_dir.join("presets")
    }

    pub(super) fn load_system_result(&self, request: &RuntimePlatformRequest) -> Vec<HostMessage> {
        let result = match self.load_system_payload() {
            Ok(payload) => RuntimeStoreResult::LoadSystemResult { payload },
            Err(error) => request.failure_result(format!("System load failed: {error}")),
        };
        vec![HostMessage::RuntimeResult {
            result: result.with_identity(request.request_id.clone(), request.revision),
        }]
    }

    pub(super) fn reset_system_result(&self, request: &RuntimePlatformRequest) -> Vec<HostMessage> {
        let result = match self.reset_system_payload() {
            Ok(system) => RuntimeStoreResult::LoadSystemResult {
                payload: Some(system),
            },
            Err(error) => request.failure_result(format!("System reset failed: {error}")),
        };
        vec![HostMessage::RuntimeResult {
            result: result.with_identity(request.request_id.clone(), request.revision),
        }]
    }

    fn reset_system_payload(&self) -> Result<serde_json::Value, String> {
        let system = crate::store_startup::factory_system_document()?;
        let stamp = playback_runtime::fresh_preset_name();
        store_files::copy_file_aside(&self.store_dir, "system.json", "pre-reset", &stamp)?;
        write_json_atomically(&self.store_dir.join("system.json"), &system)?;
        Ok(system)
    }

    fn load_system_payload(&self) -> Result<Option<serde_json::Value>, String> {
        read_json_file(&self.store_dir.join("system.json"))
    }

    pub(super) fn list_preset_names(&self) -> Result<Vec<String>, String> {
        store_files::list_presets(&self.presets_dir())
    }

    pub(super) fn load_preset_result(
        &self,
        request: &RuntimePlatformRequest,
        name: &str,
    ) -> Vec<HostMessage> {
        if self.pending_default_save.is_pending() {
            return vec![HostMessage::RuntimeResult {
                result: pending_patch_load_failure(RuntimeOperation::StoreLoadPreset)
                    .with_identity(request.request_id.clone(), request.revision),
            }];
        }
        let result = match self.load_validated_preset(name) {
            Ok(payload) => RuntimeStoreResult::LoadPresetResult {
                name: name.to_string(),
                payload,
            }
            .with_identity(request.request_id.clone(), request.revision),
            Err(message) => RuntimeStoreResult::RuntimeFailure {
                error: request.failure_facts(message),
            },
        };
        vec![HostMessage::RuntimeResult { result }]
    }

    fn load_validated_preset(&self, name: &str) -> Result<Option<serde_json::Value>, String> {
        let Some(patch) = self.load_preset_payload(name)? else {
            return Ok(None);
        };
        let system = self
            .load_system_payload()?
            .ok_or_else(|| "System settings are missing".to_string())?;
        playback_runtime::compose_system_patch_documents(&system, &patch)?;
        Ok(Some(patch))
    }

    /// The System check the boards run before writing a patch: the reason when the patch doesn't fit
    /// the stored System. A System that can't be read leaves the check to the write itself, so a
    /// held default save keeps waiting for the card instead of being dropped.
    pub(super) fn refused_patch(&self, patch: &serde_json::Value) -> Option<String> {
        let system = self.load_system_payload().ok().flatten()?;
        playback_runtime::compose_system_patch_documents(&system, patch).err()
    }

    pub(super) fn load_preset_payload(
        &self,
        name: &str,
    ) -> Result<Option<serde_json::Value>, String> {
        read_json_file(&store_files::preset_path(&self.presets_dir(), name)?)
    }

    pub(super) fn preset_exists(&self, name: &str) -> Result<bool, String> {
        store_files::preset_exists(&self.presets_dir(), name)
    }

    pub(super) fn rename_target_taken(&self, from: &str, name: &str) -> Result<bool, String> {
        store_files::rename_target_taken(&self.presets_dir(), from, name)
    }

    pub(super) fn save_preset_payload(
        &self,
        name: &str,
        payload: &serde_json::Value,
    ) -> Result<bool, String> {
        store_files::save_preset(&self.presets_dir(), name, payload)
    }

    pub(super) fn rename_preset_payload(&self, from: &str, name: &str) -> Result<bool, String> {
        store_files::rename_preset(&self.presets_dir(), from, name)
    }

    pub(super) fn delete_preset_payload(&self, name: &str) -> Result<bool, String> {
        store_files::delete_preset(&self.presets_dir(), name)
    }

    pub(super) fn load_default_result(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, String> {
        if self.pending_default_save.is_pending() {
            return Ok(vec![HostMessage::RuntimeResult {
                result: pending_patch_load_failure(RuntimeOperation::StoreLoadDefault)
                    .with_identity(request.request_id.clone(), request.revision),
            }]);
        }
        match self.load_default_payload()? {
            Ok(payload) => Ok(vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::LoadDefaultResult { payload }
                    .with_identity(request.request_id.clone(), request.revision),
            }]),
            Err(error) => Ok(vec![HostMessage::RuntimeResult {
                result: request.identified_answer(
                    request.failure_result(format!("Default load failed: {error}")),
                ),
            }]),
        }
    }

    pub(super) fn save_default_result(
        &mut self,
        request: &RuntimePlatformRequest,
        payload: &serde_json::Value,
        mode: Option<playback_runtime::DefaultSaveMode>,
    ) -> Result<Vec<HostMessage>, String> {
        if let Some(refusal) = self.refused_patch(payload) {
            return Ok(refused_write(request, refusal, "Save default"));
        }
        if mode == Some(playback_runtime::DefaultSaveMode::Deferred) {
            self.pending_default_save.schedule(
                payload.clone(),
                Instant::now() + Duration::from_millis(DEFERRED_DEFAULT_SAVE_MS),
                request.clone(),
            );
            return Ok(vec![]);
        }
        self.pending_default_save.cancel();
        self.save_default_payload(payload)?;
        Ok(vec![HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SaveDefaultResult {
                ok: true,
                is_auto: None,
            },
        }])
    }

    pub(super) fn save_backup_payload(&self, payload: &serde_json::Value) -> Result<(), String> {
        store_files::write_rotated_backup(&self.store_dir.join("backups"), payload)
    }

    pub(super) fn save_recovery_payload(&self, payload: &serde_json::Value) -> Result<(), String> {
        write_json_atomically(&store_files::recovery_patch_path(&self.store_dir), payload)
    }

    fn load_default_payload(&self) -> Result<Result<Option<serde_json::Value>, String>, String> {
        let path = default_patch_path(&self.store_dir);
        if !path.is_file() {
            return Ok(Ok(None));
        }
        let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        Ok(serde_json::from_str(&content)
            .map(Some)
            .map_err(|e| e.to_string()))
    }
}

fn pending_patch_load_failure(operation: RuntimeOperation) -> RuntimeStoreResult {
    RuntimeStoreResult::RuntimeFailure {
        error: RuntimeErrorFacts::new(
            RuntimeErrorDomain::Storage,
            RuntimeErrorCode::OperationFailed,
            operation,
            Some("Save pending, try again".to_string()),
        ),
    }
}

/// A patch the System check refused reads as invalid data, not as SD trouble.
pub(super) fn refused_write(
    request: &RuntimePlatformRequest,
    refusal: String,
    what: &str,
) -> Vec<HostMessage> {
    vec![HostMessage::RuntimeResult {
        result: request
            .identified_answer(request.invalid_payload_result(format!("{what} failed: {refusal}"))),
    }]
}
