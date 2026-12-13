use crate::native_menu::PlatformAction;
use crate::protocol::RuntimeOperation;

use super::{NativeManualSaveRequest, NativeMenuAction, NativeRunner};

impl NativeRunner {
    /// A patch write is in flight, or Auto Save still owes the current patch one.
    fn patch_save_pending(&self) -> bool {
        self.patch_write_in_flight()
            || (self.auto_save_default
                && (self.pending.pending_autosave_payload_due_at.is_some() || self.config_dirty))
    }

    fn patch_write_in_flight(&self) -> bool {
        self.restart_settings.has_pending_patch_write()
            || self.pending.pending_save_revision.is_some()
            || matches!(
                &self.pending.manual_save_request,
                Some(NativeManualSaveRequest::Default)
            )
    }

    /// Whether the patch load `load` runs now; otherwise it waits for the current patch to be
    /// saved first.
    pub(super) fn admit_patch_load(&mut self, load: &PlatformAction) -> bool {
        if !self.patch_save_pending() {
            self.pending.patch_load_after_save = None;
            return true;
        }
        self.pending.patch_load_after_save = Some(load.clone());
        self.save_patch_before_load();
        self.show_toast("Saving, then loading");
        false
    }

    /// Runs a waiting load once its save has landed; a failed save drops it.
    pub(super) fn continue_patch_load_after_save(
        &mut self,
        operation: &RuntimeOperation,
        succeeded: bool,
    ) {
        if self.pending.patch_load_after_save.is_none() {
            return;
        }
        if *operation == RuntimeOperation::StoreSaveDefault && !succeeded {
            self.pending.patch_load_after_save = None;
            self.show_toast("Not saved, so not loaded. Check the SD card.");
            return;
        }
        if self.patch_save_pending() {
            self.save_patch_before_load();
            return;
        }
        let Some(load) = self.pending.patch_load_after_save.take() else {
            return;
        };
        let effect = match load {
            PlatformAction::FactoryLoad => {
                self.begin_factory_load();
                Ok(None)
            }
            PlatformAction::SystemClearAll => self.clear_patch_state().map(|()| None),
            other => self.platform_effect_for_action(&other),
        };
        match effect {
            Ok(Some(effect)) => self.outbox.push_platform_effect(effect),
            Ok(None) => {}
            Err(error) => self.show_toast(format!("Not loaded: {error}")),
        }
    }

    fn save_patch_before_load(&mut self) {
        if self.patch_write_in_flight() {
            return;
        }
        self.pending.pending_autosave_payload_due_at = None;
        let save = NativeMenuAction::PlatformEffect(PlatformAction::DefaultSave);
        if let Ok(Some(effect)) = self.execute_confirmed_action(save) {
            self.outbox.push_platform_effect(effect);
        }
    }
}
