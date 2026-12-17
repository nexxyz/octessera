use crate::native_menu::{NativeMenuAction, PlatformAction};
use crate::protocol::{RuntimePlatformEffect, RuntimeStoreResult};
use serde_json::Value;
use std::sync::Arc;

use super::super::restart_settings::{
    is_restart_setting, DefaultSaveScope, DefaultWriteCompletion,
};
use super::super::{NativeConfirmDialog, NativeManualSaveRequest, NativeRunner};

impl NativeRunner {
    pub(in crate::native_runner) fn begin_system_parameter_edit(&mut self, key: &str) {
        if let Ok(document) =
            super::super::system_persistence::SystemPersistenceState::document_for_ordinary_save(
                self,
            )
        {
            if let Some(value) =
                super::super::system_persistence::SystemPersistenceState::ordinary_system_value(
                    &document, key,
                )
            {
                self.pending.system_persistence.begin_edit(key, value);
            }
        }
    }

    pub(in crate::native_runner) fn finish_system_parameter_edit(&mut self, key: &str) {
        let Ok(document) =
            super::super::system_persistence::SystemPersistenceState::document_for_ordinary_save(
                self,
            )
        else {
            return;
        };
        let Some(value) =
            super::super::system_persistence::SystemPersistenceState::ordinary_system_value(
                &document, key,
            )
        else {
            return;
        };
        if !self.pending.system_persistence.finish_edit(key, &value) {
            if let Ok(live_document) =
                super::super::system_persistence::SystemPersistenceState::system_document(self)
            {
                self.pending
                    .system_persistence
                    .clear_dirty_if_matches_baseline(&live_document);
            }
            return;
        }
        self.save_system_document(&document);
        if super::super::device_config_apply::is_device_config_key(key) {
            if key == "usb.midiOutEnabled" && self.audio_io.usb_midi_out_enabled {
                self.midi_picks.usb_midi_switched_on();
            }
            self.apply_device_config(document);
        }
    }

    /// Saves a System change that is not a menu edit, such as a MIDI port or a sample favorite.
    pub(in crate::native_runner) fn save_system_change(&mut self) {
        if let Ok(document) =
            super::super::system_persistence::SystemPersistenceState::document_for_ordinary_save(
                self,
            )
        {
            self.save_system_document(&document);
        }
    }

    fn save_system_document(&mut self, document: &Value) {
        let Some(dirty_revision) = self.pending.system_persistence.dirty_revision else {
            return;
        };
        if self
            .pending
            .system_persistence
            .complete_auto_save(document.clone(), dirty_revision)
        {
            self.outbox
                .push_platform_effect(RuntimePlatformEffect::StoreSaveSystem {
                    payload: document.clone(),
                });
        }
    }

    pub(in crate::native_runner) fn finish_restart_sensitive_edit(&mut self, key: &str) {
        if !is_restart_setting(key) {
            return;
        }
        let current = self.config_payload();
        if self.restart_settings.finish_edit(&current) {
            self.commit_restart_sensitive_setting();
        }
    }

    pub(in crate::native_runner) fn commit_restart_sensitive_setting(&mut self) {
        self.mark_system_dirty();
        if self.menu.state.editing {
            return;
        }
        let current = self.config_payload();
        if self.restart_settings.is_saving() {
            self.show_toast("Still saving. Try again in a few seconds.");
            return;
        }
        let setting_payload = (!self.restart_settings.has_pending_write())
            .then(|| self.setting_payload_for_restart(&current))
            .flatten();
        self.restart_settings.open_save_choice(setting_payload);
        self.display.confirm_dialog = Some(self.save_choice_dialog());
    }

    pub(super) fn start_restart_system_save(&mut self, payload: Value, scope: DefaultSaveScope) {
        if self.restart_settings.has_pending_write()
            || self.pending.system_persistence.has_pending_request()
            || self.pending.system_persistence.has_completed_auto_save()
        {
            self.show_toast("Still saving. Try again in a few seconds.");
            return;
        }
        if !self
            .restart_settings
            .start_write(payload.clone(), scope, self.config_revision, None)
        {
            self.display.confirm_dialog = Some(self.save_choice_dialog());
            return;
        }
        self.display.confirm_dialog = Some(saving_dialog());
        self.forget_shown_save_failure(&crate::RuntimeOperation::StoreSaveSystem);
        self.outbox
            .push_platform_effect(RuntimePlatformEffect::StoreSaveSystem { payload });
    }

    pub fn register_native_default_write(
        &mut self,
        request_id: &str,
        revision: u64,
        is_auto: bool,
    ) -> bool {
        let scope = if is_auto {
            DefaultSaveScope::Autosave
        } else {
            DefaultSaveScope::Ordinary
        };
        if !self
            .restart_settings
            .register_native_write_with_patch_revision(
                request_id,
                revision,
                scope,
                self.dirty_revision,
            )
        {
            return false;
        }
        self.pending.pending_save_revision = Some(revision);
        true
    }

    pub fn attach_native_default_write_payload(
        &mut self,
        request_id: &str,
        revision: u64,
        payload: Arc<Value>,
    ) -> bool {
        self.restart_settings
            .attach_native_payload(request_id, revision, payload)
    }

    pub(in crate::native_runner) fn register_default_write(
        &mut self,
        payload: Value,
        scope: DefaultSaveScope,
    ) -> bool {
        let revision = payload
            .get("revision")
            .and_then(Value::as_u64)
            .unwrap_or(self.config_revision);
        self.restart_settings
            .track_write(payload, scope, revision, self.dirty_revision)
    }

    pub(in crate::native_runner) fn register_default_write_request(
        &mut self,
        request_id: &str,
        revision: Option<u64>,
    ) {
        self.restart_settings.register_request(request_id, revision);
    }

    pub(in crate::native_runner) fn pending_default_write_revision(&self) -> Option<u64> {
        self.restart_settings.pending_write_revision()
    }

    pub(in crate::native_runner) fn abandon_pending_default_write(&mut self) {
        self.restart_settings.abandon_pending_write();
        self.restart_settings.cancel();
        self.pending.pending_save_revision = None;
        self.display.confirm_dialog = None;
    }

    pub(in crate::native_runner) fn reboot_blocked_by_pending_saves(&self) -> Option<&'static str> {
        self.shutdown_blocked_by_pending_saves()
            .or_else(|| self.unsaved_patch_blocks_reboot())
    }

    /// What stops Shutdown: a System edit not saved yet, or a System, patch or preset write still
    /// running. An unsaved patch does not; the recovery copy keeps it.
    pub(in crate::native_runner) fn shutdown_blocked_by_pending_saves(
        &self,
    ) -> Option<&'static str> {
        if self.pending.system_persistence.has_pending_request()
            || self.pending.system_persistence.has_completed_auto_save()
        {
            return Some("Still saving. Try again in a few seconds.");
        }
        if self.pending.system_persistence.dirty_revision.is_some() {
            return Some("Save or apply System settings first");
        }
        if self.restart_settings.has_pending_patch_write()
            || self.pending.pending_save_revision.is_some()
            || matches!(
                &self.pending.manual_save_request,
                Some(NativeManualSaveRequest::Default)
            )
        {
            return Some("Still saving your patch. Try again in a few seconds.");
        }
        if self.pending.native_preset_write.is_some()
            || matches!(
                &self.pending.manual_save_request,
                Some(NativeManualSaveRequest::Preset { .. })
            )
        {
            return Some("Still saving the preset. Try again in a few seconds.");
        }
        None
    }

    fn unsaved_patch_blocks_reboot(&self) -> Option<&'static str> {
        self.config_dirty.then_some(if self.auto_save_default {
            "Still saving your patch. Try again in a few seconds."
        } else {
            "Save the patch first"
        })
    }

    pub(in crate::native_runner) fn system_apply_pending(&self) -> bool {
        self.restart_settings
            .pending_write_scope()
            .is_some_and(DefaultSaveScope::is_restart)
    }

    pub(in crate::native_runner) fn apply_restart_default_save_result(
        &mut self,
        result: &RuntimeStoreResult,
        request_id: &str,
        revision: Option<u64>,
    ) -> Option<DefaultWriteCompletion> {
        if result.operation() != crate::RuntimeOperation::StoreSaveDefault {
            return None;
        }
        self.apply_restart_save_completion(result, request_id, revision, true)
    }

    pub(in crate::native_runner) fn apply_restart_system_save_result(
        &mut self,
        result: &RuntimeStoreResult,
        request_id: &str,
        revision: Option<u64>,
    ) -> Option<DefaultWriteCompletion> {
        if result.operation() != crate::RuntimeOperation::StoreSaveSystem {
            return None;
        }
        self.apply_restart_save_completion(result, request_id, revision, false)
    }

    fn apply_restart_save_completion(
        &mut self,
        result: &RuntimeStoreResult,
        request_id: &str,
        revision: Option<u64>,
        retry_patch_autosave: bool,
    ) -> Option<DefaultWriteCompletion> {
        let completion = self.restart_settings.acknowledge_request(
            request_id,
            revision,
            result.error_facts().is_none(),
            self.dirty_revision,
        )?;
        if self.pending.pending_save_revision == Some(completion.revision) {
            self.pending.pending_save_revision = None;
        }
        if retry_patch_autosave && !completion.succeeded && self.auto_save_default {
            self.pending.pending_autosave_payload_due_at =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(150));
        }
        if completion.restart_flow {
            if completion.succeeded {
                if completion.scope == DefaultSaveScope::RestartSetting {
                    self.reconcile_dirty_with_persisted_default();
                }
                self.display.confirm_dialog = Some(restart_choice_dialog());
            } else {
                self.display.confirm_dialog = None;
                self.show_toast("Not saved. Check the SD card.");
            }
        } else {
            self.refresh_restart_save_choice();
        }
        Some(completion)
    }

    pub(in crate::native_runner) fn cancel_restart_flow(&mut self) {
        self.restart_settings.cancel();
        self.display.confirm_dialog = None;
    }

    /// The Apply System dialog's `Save this one`: saves only the setting that needs the restart.
    pub(in crate::native_runner) fn save_restart_setting(
        &mut self,
    ) -> Result<Option<RuntimePlatformEffect>, String> {
        if self.restart_settings.has_pending_write() {
            self.display.confirm_dialog = Some(self.save_choice_dialog());
            return Ok(None);
        }
        if !self.restart_settings.is_save_choice() {
            return Ok(None);
        }
        let Some(payload) = self.setting_payload_for_restart(&self.config_payload()) else {
            return Ok(None);
        };
        self.start_restart_system_save(payload, DefaultSaveScope::RestartSetting);
        Ok(None)
    }

    /// The Apply System dialog's `Save System`.
    pub(in crate::native_runner) fn save_restart_everything(
        &mut self,
    ) -> Result<Option<RuntimePlatformEffect>, String> {
        if !self.restart_settings.is_save_choice() {
            return Ok(None);
        }
        if self.restart_settings.has_pending_write() {
            self.display.confirm_dialog = Some(self.save_choice_dialog());
            return Ok(None);
        }
        let payload =
            super::super::system_persistence::SystemPersistenceState::system_document(self)?;
        self.start_restart_system_save(payload, DefaultSaveScope::RestartEverything);
        Ok(None)
    }

    /// After Factory System: the reset applied live, except Perf. Mode, which needs the restart.
    pub(in crate::native_runner) fn offer_restart_after_system_reset(
        &mut self,
        perf_mode_changed: bool,
    ) {
        self.restart_settings.open_restart_choice();
        let lines = if perf_mode_changed {
            vec![
                "Settings reset.".into(),
                "Perf. Mode changes".into(),
                "after a restart.".into(),
                "Restart the app?".into(),
            ]
        } else {
            vec!["Settings reset.".into(), "Restart now?".into()]
        };
        self.display.confirm_dialog = Some(NativeConfirmDialog {
            lines,
            ..restart_choice_dialog()
        });
    }

    /// The Restart? dialog's `Restart now`, once the restart save is done.
    pub(in crate::native_runner) fn restart_app_after_save(
        &mut self,
    ) -> Result<Option<RuntimePlatformEffect>, String> {
        if !self.restart_settings.is_restart_choice() {
            return Ok(None);
        }
        self.restart_settings.continue_after_save();
        self.start_power_action(RuntimePlatformEffect::RestartApp)
    }

    fn reconcile_dirty_with_persisted_default(&mut self) {
        if let Ok(current) =
            super::super::system_persistence::SystemPersistenceState::system_document(self)
        {
            if current == *self.restart_settings.persisted_default {
                self.pending.system_persistence.dirty_revision = None;
            } else if self.pending.system_persistence.dirty_revision.is_none() {
                self.mark_system_dirty();
            }
        }
    }

    fn setting_payload_for_restart(&self, current: &Value) -> Option<Value> {
        let payload = self.restart_settings.setting_payload(current)?;
        let patch = super::super::split_system_patch_documents(current)
            .ok()?
            .patch;
        super::super::compose_system_patch_documents(&payload, &patch)
            .is_ok()
            .then_some(payload)
    }

    fn refresh_restart_save_choice(&mut self) {
        if !self.restart_settings.is_save_choice() || self.restart_settings.has_pending_write() {
            return;
        }
        let payload = self.setting_payload_for_restart(&self.config_payload());
        self.restart_settings
            .update_save_choice_setting_payload(payload.clone());
        self.display.confirm_dialog = Some(self.save_choice_dialog());
    }

    fn save_choice_dialog(&self) -> NativeConfirmDialog {
        save_choice_dialog(
            self.restart_settings
                .save_choice_setting_payload()
                .is_some(),
        )
    }
}

fn save_choice_dialog(can_save_setting: bool) -> NativeConfirmDialog {
    let mut options = vec!["Cancel".into()];
    if can_save_setting {
        options.push("Save this one".into());
    }
    options.push("Save System".into());
    NativeConfirmDialog {
        title: "Apply System".into(),
        lines: vec!["Restart required.".into()],
        options,
        cursor: 0,
        action: NativeMenuAction::PlatformEffect(PlatformAction::RestartSaveChoice),
        cancel_toast: Some("Canceled".into()),
        confirm_before_execute: false,
    }
}

fn saving_dialog() -> NativeConfirmDialog {
    NativeConfirmDialog {
        title: "Saving...".into(),
        lines: vec!["Please wait".into()],
        options: Vec::new(),
        cursor: 0,
        action: NativeMenuAction::PlatformEffect(PlatformAction::RestartSaving),
        cancel_toast: None,
        confirm_before_execute: false,
    }
}

fn restart_choice_dialog() -> NativeConfirmDialog {
    NativeConfirmDialog {
        title: "Restart?".into(),
        lines: vec![
            "System saved.".into(),
            "Restart the app".into(),
            "to apply?".into(),
        ],
        options: vec!["Continue".into(), "Restart now".into()],
        cursor: 0,
        action: NativeMenuAction::PlatformEffect(PlatformAction::RestartApp),
        cancel_toast: None,
        confirm_before_execute: false,
    }
}
