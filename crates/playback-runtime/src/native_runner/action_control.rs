use crate::native_menu::{NativeMenuAction, PlatformAction};
use crate::native_runner::{InstrumentType, MixerRoute};
use crate::protocol::RuntimePlatformEffect;

mod factory_instrument_load;
mod platform_action_dispatch;

use super::{
    derive_instrument_name, native_binding_from_spec, NativeInstrumentSlot,
    NativeManualSaveRequest, NativeRunner,
};

impl NativeRunner {
    pub(super) fn execute_confirmed_action(
        &mut self,
        action: NativeMenuAction,
    ) -> Result<Option<RuntimePlatformEffect>, String> {
        self.execute_menu_action_inner(action, true)
    }

    pub(super) fn execute_menu_action(
        &mut self,
        action: NativeMenuAction,
    ) -> Result<Option<RuntimePlatformEffect>, String> {
        self.execute_menu_action_inner(action, false)
    }

    fn execute_menu_action_inner(
        &mut self,
        action: NativeMenuAction,
        confirmed: bool,
    ) -> Result<Option<RuntimePlatformEffect>, String> {
        if !confirmed {
            if let Some(confirm) = self.confirmation_for_action(&action) {
                self.display.confirm_dialog = Some(confirm);
                return Ok(None);
            }
        }
        match action {
            NativeMenuAction::BehaviorAction(action_type) => {
                self.trigger_behavior_action(action_type)?;
                Ok(None)
            }
            NativeMenuAction::LayerBehaviorAction { .. } => {
                Err("a layer behavior action runs as a bound click".into())
            }
            NativeMenuAction::SelectBehavior(behavior_id) => {
                self.select_behavior(&behavior_id)?;
                Ok(None)
            }
            NativeMenuAction::SelectLayerBehavior {
                layer_index,
                behavior_id,
            } => {
                self.select_layer_behavior(layer_index, &behavior_id)?;
                Ok(None)
            }
            NativeMenuAction::SelectNoteSet {
                layer_index,
                note_set_id,
            } => {
                self.select_note_set(layer_index, &note_set_id)?;
                Ok(None)
            }
            NativeMenuAction::NavigateBack => {
                self.menu.back();
                Ok(None)
            }
            NativeMenuAction::PlatformEffect(action) => {
                if self.queue_music_first_manual_save(&action) {
                    Ok(None)
                } else {
                    self.execute_platform_action(action)
                }
            }
            NativeMenuAction::SetParamBinding { target, binding } => {
                self.set_param_binding_target(&target, Some(native_binding_from_spec(binding)));
                Ok(None)
            }
            NativeMenuAction::ClearParamBinding { target } => {
                self.set_param_binding_target(&target, None);
                Ok(None)
            }
            NativeMenuAction::SetAuxClick { index, action } => {
                self.set_aux_click_binding(index, false, action.map(|action| *action));
                Ok(None)
            }
            NativeMenuAction::SetShiftAuxClick { index, action } => {
                self.set_aux_click_binding(index, true, action.map(|action| *action));
                Ok(None)
            }
            NativeMenuAction::SetFaderTileAction { shifted, action } => {
                self.set_fader_tile_action(shifted, action.map(|action| *action));
                Ok(None)
            }
            NativeMenuAction::CloneInstrument { index } => {
                self.clone_instrument(index);
                Ok(None)
            }
            NativeMenuAction::ResetInstrument { index } => {
                self.reset_instrument(index);
                self.drop_arp_notes(|press| usize::from(press.key.slot) == index);
                Ok(None)
            }
            NativeMenuAction::RestartActiveLayer => {
                self.execute_menu_action(NativeMenuAction::RestartLayer {
                    layer_index: self.active_layer_index,
                })
            }
            NativeMenuAction::RestartLayer { layer_index } => {
                if !self.layer_is_empty(layer_index) {
                    self.restart_layer(layer_index)?;
                    self.show_toast(format!("L{} restarted", layer_index + 1));
                }
                Ok(None)
            }
            NativeMenuAction::TypeDefaults(slot) => {
                self.reset_type_to_defaults(slot);
                Ok(None)
            }
        }
    }

    /// Refuses a preset save with a toast when it would add a preset past the most a backup
    /// holds.
    pub(super) fn preset_limit_refuses_save(&mut self, action: &PlatformAction) -> bool {
        if !self.patch_store.preset_save_past_limit(action) {
            return false;
        }
        self.show_toast(format!(
            "Not saved: {} presets max. Delete one first.",
            crate::USER_DATA_MAX_PRESETS
        ));
        true
    }

    fn queue_music_first_manual_save(&mut self, action: &PlatformAction) -> bool {
        if !self.pending.external_autosave_deferred || !action.is_manual_save() {
            return false;
        }
        if *action == PlatformAction::PresetSaveCurrent
            && self.patch_store.current_preset_name.is_none()
        {
            self.show_toast("No preset loaded");
            return true;
        }
        if *action == PlatformAction::PresetRenameApply
            && self.patch_store.preset_rename_source.is_none()
        {
            self.show_toast("No preset picked");
            return true;
        }
        if self.preset_limit_refuses_save(action) {
            return true;
        }
        if self.pending.manual_save_request.is_some() {
            self.show_toast("Still saving. Try again in a few seconds.");
            return true;
        }
        let request = if *action == PlatformAction::DefaultSave {
            if self.restart_settings.has_pending_write() {
                self.show_toast("Still saving. Try again in a few seconds.");
                return true;
            }
            self.forget_shown_save_failure(&crate::RuntimeOperation::StoreSaveDefault);
            NativeManualSaveRequest::Default
        } else {
            if self.pending.native_preset_write.is_some() {
                self.show_toast("Still saving. Try again in a few seconds.");
                return true;
            }
            let name = if *action == PlatformAction::PresetSaveCurrent {
                self.patch_store
                    .current_preset_name
                    .clone()
                    .expect("checked current preset")
            } else {
                crate::clean_preset_name(&self.patch_store.preset_draft_name)
            };
            let rename_from = (*action == PlatformAction::PresetRenameApply)
                .then(|| self.patch_store.preset_rename_source.clone())
                .flatten();
            NativeManualSaveRequest::Preset {
                mode: (*action == PlatformAction::PresetSaveCurrent
                    || (rename_from.as_ref() != Some(&name)
                        && self.patch_store.preset_names.contains(&name)))
                .then_some(crate::PresetSaveMode::Overwrite),
                name,
                rename_from,
            }
        };
        self.pending.manual_save_request = Some(request);
        true
    }

    /// Reboots, shuts down or restarts the app (`effect`) after a recovery save of the patch.
    pub(super) fn start_power_action(
        &mut self,
        effect: RuntimePlatformEffect,
    ) -> Result<Option<RuntimePlatformEffect>, String> {
        let toast = match effect {
            RuntimePlatformEffect::Reboot => "Rebooting",
            RuntimePlatformEffect::RestartApp => "Restarting",
            RuntimePlatformEffect::Shutdown => "Shutting down",
            other => return Err(format!("not a power action: {other:?}")),
        };
        if self.pending.system_persistence.has_pending_save()
            || self.pending.system_persistence.has_completed_auto_save()
        {
            self.display.confirm_dialog = None;
            self.show_toast("Still saving. Try again in a few seconds.");
            return Ok(None);
        }
        let blocked = self.power_blocked_by_pending_saves().or_else(|| {
            (effect == RuntimePlatformEffect::RestartApp)
                .then(|| self.unsaved_patch_blocks_app_restart())
                .flatten()
        });
        if let Some(message) = blocked {
            self.display.confirm_dialog = None;
            self.show_toast(message);
            return Ok(None);
        }
        self.display.oled_mode = super::NativeOledMode::Splash;
        self.display.oled_splash_text = super::OLED_SHUTDOWN_SPLASH_KEY.into();
        self.display.oled_splash_until = Some(
            std::time::Instant::now()
                + std::time::Duration::from_millis(super::OLED_SHUTDOWN_SPLASH_FAILSAFE_MS),
        );
        self.show_toast(toast);
        self.outbox.push_platform_effect(effect);
        self.recovery_save_effect()
    }

    fn clone_instrument(&mut self, index: usize) {
        let Some(source) = self.instruments.get(index).cloned() else {
            return;
        };
        let Some(target_index) = self
            .instruments
            .iter()
            .position(|instrument| instrument.kind == InstrumentType::None)
        else {
            self.show_toast("All slots in use");
            return;
        };
        let mut clone = source;
        clone.auto_name = true;
        clone.name = derive_instrument_name(target_index, clone.kind);
        clone.midi_enabled = false;
        clone.midi_drum.settings.enabled = false;
        clone.midi_channel = (target_index + 1).min(16) as u8;
        let previous = std::mem::replace(&mut self.instruments[target_index], clone);
        self.apply_replaced_instrument(target_index, previous.route);
        self.show_toast(format!("Cloned to I{}", target_index + 1));
    }

    fn reset_instrument(&mut self, index: usize) {
        if index >= self.instruments.len() {
            return;
        }
        self.release_instrument_keys(index);
        let previous = std::mem::replace(
            &mut self.instruments[index],
            NativeInstrumentSlot::reset(index),
        );
        self.apply_replaced_instrument(index, previous.route);
        self.show_toast(format!("Reset I{}", index + 1));
    }

    fn apply_replaced_instrument(&mut self, index: usize, previous_route: MixerRoute) {
        self.let_go_of_rows(&format!("instruments.{index}."), |_| true);
        self.reset_bend_row(index);
        if self.instruments[index].route != previous_route {
            self.commit_full_configuration_runtime_plan();
        } else {
            self.queue_instrument_slot_config(index);
        }
        self.queue_slot_bends();
        self.mark_config_dirty();
        let open_groups = self.menu.state.stack.len();
        self.show_instrument_identity_rows(index);
        let type_key = format!("instruments.{index}.type");
        if self.menu.state.stack.len() < open_groups && self.menu.open_page_has_key(&type_key) {
            self.menu.focus_item_key(&type_key);
        }
    }
}
