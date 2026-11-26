use crate::protocol::RuntimePlatformRequest;

use super::super::{NativeRunner, RuntimeUserDataRestorePhase, RuntimeUserDataRestoreStatus};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::native_runner) struct NativeUserDataRestoreState {
    pub(in crate::native_runner) status: RuntimeUserDataRestoreStatus,
    pub(in crate::native_runner) request_id: Option<String>,
    pub(super) revision: Option<u64>,
    pub(super) rehydration_pending: bool,
    pub(super) patch_request_id: Option<String>,
    pub(super) patch_revision: Option<u64>,
    pub(super) patch_result_handled: bool,
    pub(super) device_apply_pending: bool,
}

impl NativeRunner {
    pub(in crate::native_runner) fn apply_user_data_restore_status(
        &mut self,
        status: RuntimeUserDataRestoreStatus,
        request_id: Option<String>,
        revision: Option<u64>,
    ) {
        if let Some(current) = self.display.user_data_restore.as_ref() {
            if current.rehydration_pending && current.request_id.as_deref() != request_id.as_deref()
            {
                return;
            }
            if matches!((current.revision, revision), (Some(old), Some(new)) if new < old) {
                return;
            }
            if current.request_id == request_id
                && restore_phase_rank(&status.phase) < restore_phase_rank(&current.status.phase)
            {
                return;
            }
            if current.request_id == request_id
                && matches!(
                    (&current.status.phase, &status.phase),
                    (
                        RuntimeUserDataRestorePhase::Succeeded
                            | RuntimeUserDataRestorePhase::Failed
                            | RuntimeUserDataRestorePhase::FailedUnchanged
                            | RuntimeUserDataRestorePhase::EarlierRestoreUnfinished,
                        RuntimeUserDataRestorePhase::Succeeded
                            | RuntimeUserDataRestorePhase::Failed
                            | RuntimeUserDataRestorePhase::FailedUnchanged
                            | RuntimeUserDataRestorePhase::EarlierRestoreUnfinished
                    )
                )
            {
                return;
            }
        }
        if matches!(
            status.phase,
            RuntimeUserDataRestorePhase::Restoring
                | RuntimeUserDataRestorePhase::Succeeded
                | RuntimeUserDataRestorePhase::Failed
                | RuntimeUserDataRestorePhase::FailedUnchanged
                | RuntimeUserDataRestorePhase::EarlierRestoreUnfinished
        ) {
            self.abandon_pending_default_write();
        }
        if matches!(
            status.phase,
            RuntimeUserDataRestorePhase::Restoring | RuntimeUserDataRestorePhase::Succeeded
        ) {
            self.pending.pending_default_load_request = None;
        }
        // Input is blocked while a restore runs, so its progress and result wake the screen.
        self.record_display_interaction();
        let rehydration_pending = status.phase == RuntimeUserDataRestorePhase::Succeeded;
        if status.phase == RuntimeUserDataRestorePhase::Failed {
            self.abandon_pending_default_write();
        }
        self.display.user_data_restore = Some(NativeUserDataRestoreState {
            status,
            request_id,
            revision,
            rehydration_pending,
            patch_request_id: None,
            patch_revision: None,
            patch_result_handled: false,
            device_apply_pending: false,
        });
        if rehydration_pending {
            self.outbox
                .push_platform_effect(super::super::RuntimePlatformEffect::StoreLoadSystem);
        }
    }

    /// Main or Back closes a finished restore's screen; nothing gets past a running one.
    pub(in crate::native_runner) fn handle_user_data_restore_input(
        &mut self,
        input: crate::native_runner::DeviceInput,
    ) -> Result<Vec<crate::protocol::RunnerMessage>, String> {
        use crate::native_runner::DeviceInput;
        if !self.user_data_restore_is_active()
            && (matches!(
                input,
                DeviceInput::EncoderPress { ref id }
                    if id.as_deref().unwrap_or("main") == "main"
            ) || matches!(input, DeviceInput::ButtonA { pressed } if pressed.unwrap_or(true)))
        {
            self.display.user_data_restore = None;
        }
        self.messages_with_snapshot()
    }

    pub(in crate::native_runner) fn user_data_restore_is_active(&self) -> bool {
        self.display
            .user_data_restore
            .as_ref()
            .is_some_and(|restore| {
                restore.status.phase == RuntimeUserDataRestorePhase::Restoring
                    || restore.rehydration_pending
            })
    }

    pub(in crate::native_runner) fn restore_rehydration_pending(&self) -> bool {
        self.display
            .user_data_restore
            .as_ref()
            .is_some_and(|restore| restore.rehydration_pending)
    }

    pub(in crate::native_runner) fn register_restore_patch_request(
        &mut self,
        request: &RuntimePlatformRequest,
    ) {
        let Some(restore) = self.display.user_data_restore.as_mut() else {
            return;
        };
        if restore.status.phase != RuntimeUserDataRestorePhase::Succeeded
            || !restore.rehydration_pending
            || restore.patch_request_id.is_some()
            || request.operation() != crate::RuntimeOperation::StoreLoadDefault
        {
            return;
        }
        restore.patch_request_id = Some(request.request_id.clone());
        restore.patch_revision = request.revision;
    }

    pub(in crate::native_runner) fn routes_restore_patch_result(
        &self,
        request_id: Option<&str>,
        revision: Option<u64>,
    ) -> bool {
        let Some(restore) = self.display.user_data_restore.as_ref() else {
            return false;
        };
        if restore.rehydration_pending {
            return true;
        }
        let Some(child_request_id) = restore.patch_request_id.as_deref() else {
            return false;
        };
        if request_id.is_none() || request_id == Some(child_request_id) {
            return true;
        }
        !self
            .pending
            .pending_default_load_request
            .as_ref()
            .is_some_and(|(expected_id, expected_revision)| {
                request_id == Some(expected_id.as_str()) && revision == *expected_revision
            })
    }

    /// Whether `accept_restore_patch_request` would take this result.
    pub(in crate::native_runner) fn would_accept_restore_patch_request(
        &self,
        request_id: Option<&str>,
        revision: Option<u64>,
    ) -> bool {
        self.display
            .user_data_restore
            .as_ref()
            .is_some_and(|restore| {
                restore.rehydration_pending
                    && !restore.patch_result_handled
                    && request_id.is_some()
                    && restore.patch_request_id.as_deref() == request_id
                    && restore.patch_revision == revision
            })
    }

    pub(in crate::native_runner) fn accept_restore_patch_request(
        &mut self,
        request_id: &str,
        revision: Option<u64>,
    ) -> bool {
        if !self.would_accept_restore_patch_request(Some(request_id), revision) {
            return false;
        }
        if let Some(restore) = self.display.user_data_restore.as_mut() {
            restore.patch_result_handled = true;
        }
        true
    }

    pub(in crate::native_runner) fn restore_blocks_config_writes(&self) -> bool {
        self.user_data_restore_is_active() || self.restore_rehydration_pending()
    }

    /// The store refuses writes until the restored Patch is acknowledged, so a
    /// restored device change applies once rehydration finishes.
    pub(in crate::native_runner) fn defer_restored_device_apply(&mut self, device_changed: bool) {
        if let Some(restore) = self.display.user_data_restore.as_mut() {
            restore.device_apply_pending = device_changed;
        }
    }

    pub(in crate::native_runner) fn finish_restore_rehydration(&mut self) {
        let device_apply_pending = {
            let Some(restore) = self.display.user_data_restore.as_mut() else {
                return;
            };
            restore.rehydration_pending = false;
            std::mem::take(&mut restore.device_apply_pending)
        };
        if device_apply_pending {
            self.apply_loaded_device_config();
        }
    }

    pub(in crate::native_runner) fn fail_restore_rehydration(&mut self) {
        {
            let Some(restore) = self.display.user_data_restore.as_mut() else {
                return;
            };
            if !restore.rehydration_pending {
                return;
            }
            restore.rehydration_pending = false;
            restore.status.phase = RuntimeUserDataRestorePhase::Failed;
        }
        self.abandon_pending_default_write();
    }

    pub(in crate::native_runner) fn fail_restore_patch_rehydration(&mut self) {
        {
            let Some(restore) = self.display.user_data_restore.as_mut() else {
                return;
            };
            if !restore.rehydration_pending {
                return;
            }
            restore.status.phase = RuntimeUserDataRestorePhase::Failed;
        }
        self.abandon_pending_default_write();
    }
}

fn restore_phase_rank(phase: &RuntimeUserDataRestorePhase) -> u8 {
    match phase {
        RuntimeUserDataRestorePhase::Restoring => 0,
        RuntimeUserDataRestorePhase::Succeeded
        | RuntimeUserDataRestorePhase::Failed
        | RuntimeUserDataRestorePhase::FailedUnchanged
        | RuntimeUserDataRestorePhase::EarlierRestoreUnfinished => 1,
    }
}
