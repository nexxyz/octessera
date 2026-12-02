use super::NativeRunner;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NativePersistenceIntent {
    revision: u64,
    default_eligible: bool,
    backup_eligible: bool,
}

impl NativePersistenceIntent {
    pub fn revision(self) -> u64 {
        self.revision
    }

    pub fn default_eligible(self) -> bool {
        self.default_eligible
    }

    pub fn backup_eligible(self) -> bool {
        self.backup_eligible
    }
}

impl NativeRunner {
    /// Whether the patch still owes Auto Save a write to the default patch.
    pub fn owes_default_autosave(&self) -> bool {
        self.config_dirty && self.auto_save_default
    }

    pub fn persistence_intent_at(&self, now: Instant) -> Option<NativePersistenceIntent> {
        let revision = self.dirty_revision.filter(|_| self.config_dirty)?;
        let restore_blocks_writes = self.restore_blocks_config_writes();
        let debounce_pending = self
            .pending
            .pending_autosave_payload_due_at
            .is_some_and(|due_at| due_at > now);
        if restore_blocks_writes || debounce_pending {
            return None;
        }

        let save_pending = self.restart_settings.has_pending_write()
            || self
                .pending
                .pending_save_revision
                .zip(self.dirty_revision)
                .is_some_and(|(pending, dirty)| pending == dirty);
        let default_eligible =
            self.auto_save_default && !save_pending && !self.restart_settings.is_editing();
        let backup_eligible = self.rolling_backups
            && self
                .patch_store
                .last_backup_save_at
                .map(|last| now.saturating_duration_since(last) >= Duration::from_secs(300))
                .unwrap_or(true);
        (default_eligible || backup_eligible).then_some(NativePersistenceIntent {
            revision,
            default_eligible,
            backup_eligible,
        })
    }

    /// Whether a System save still waits for its result, which holds the patch's Auto Save off.
    pub fn holds_system_save(&self) -> bool {
        self.restart_settings.has_pending_write()
    }

    /// The revision Auto Save still owes the default patch at exit, even while an older default
    /// write is still in flight; `None` once that revision is already being written.
    pub fn exit_default_autosave_revision(&self) -> Option<u64> {
        let revision = self
            .dirty_revision
            .filter(|_| self.owes_default_autosave())?;
        let writable = self.pending.pending_save_revision != Some(revision)
            && !self.restore_blocks_config_writes()
            && !self.restart_settings.is_editing();
        writable.then_some(revision)
    }

    /// An exit leaves an open Perf. Mode edit unconfirmed, so it no longer holds the patch save.
    pub fn abandon_restart_edit_for_exit(&mut self) {
        if self.restart_settings.is_editing() {
            self.restart_settings.cancel();
        }
    }

    pub fn mark_native_backup_issued_at(&mut self, issued_at: Instant) {
        self.patch_store.last_backup_save_at = Some(issued_at);
    }
}
