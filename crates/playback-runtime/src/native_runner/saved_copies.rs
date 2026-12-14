use serde_json::Value;

use crate::native_menu::PlatformAction;
use crate::protocol::RuntimeStoreResult;

use super::NativeRunner;

impl NativeRunner {
    /// Applies a patch a host loaded for `label` (a preset or a saved copy) as the whole patch,
    /// keeping System. A patch that doesn't fit shows `CAN'T LOAD` naming `label` and returns false.
    pub(super) fn apply_loaded_patch(
        &mut self,
        payload: Value,
        label: String,
    ) -> Result<bool, String> {
        let Err(message) = self.apply_patch_payload_preserving_device(payload) else {
            return Ok(true);
        };
        self.apply_error_presentation_result(RuntimeStoreResult::RuntimeFailure {
            error: crate::RuntimeErrorFacts::new(
                crate::RuntimeErrorDomain::Storage,
                crate::RuntimeErrorCode::InvalidPayload,
                crate::RuntimeOperation::StoreLoadPreset,
                Some(message),
            )
            .logged()
            .with_preset_name(Some(label)),
        })?;
        Ok(false)
    }

    /// The row label of a saved copy id, as the menu lists it.
    pub(super) fn saved_copy_label(&self, id: &str) -> String {
        let action = crate::native_menu::NativeMenuAction::PlatformEffect(
            PlatformAction::SavedCopyLoad(id.to_string()),
        );
        self.menu
            .action_label(&action)
            .unwrap_or_else(|| id.to_string())
    }

    pub(super) fn apply_saved_copy_result(
        &mut self,
        result: RuntimeStoreResult,
    ) -> Result<(), String> {
        match result {
            RuntimeStoreResult::ListSavedCopiesResult { copies } => {
                self.menu.show_saved_copies(&copies);
            }
            RuntimeStoreResult::LoadSavedCopyResult { payload: None, .. } => {
                self.show_toast("That copy is gone");
                self.outbox
                    .push_platform_effect(crate::RuntimePlatformEffect::StoreListSavedCopies);
            }
            RuntimeStoreResult::LoadSavedCopyResult {
                name,
                payload: Some(payload),
            } => {
                let label = self.saved_copy_label(&name);
                if self.apply_loaded_patch(payload, label)? {
                    self.show_toast("Copy loaded");
                    self.patch_store.current_preset_name = None;
                    if self.auto_save_default {
                        self.mark_fast_autosave_dirty();
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
