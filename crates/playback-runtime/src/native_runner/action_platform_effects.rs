use crate::native_menu::PlatformAction;
use crate::protocol::{RuntimeBluetoothDeviceAction, RuntimePlatformEffect};

use super::restart_settings::DefaultSaveScope;
use super::{clean_preset_name, portable_patch_payload_for_save, NativeRunner};

impl NativeRunner {
    /// Panic for the host, whose silence also ends a sounding sample preview and its mark.
    pub(super) fn midi_panic_effect(&mut self) -> RuntimePlatformEffect {
        self.display.transients.end_sample_preview();
        self.resend_all_bends();
        self.rest_all_bends();
        self.release_sustained_keys(None);
        self.release_thru_controls();
        RuntimePlatformEffect::MidiPanic
    }

    /// The host effect of a platform action, `None` for actions the runner handles itself;
    /// `execute_platform_action` decides which actions reach it.
    pub(super) fn platform_effect_for_action(
        &mut self,
        action: &PlatformAction,
    ) -> Result<Option<RuntimePlatformEffect>, String> {
        let effect = match action {
            PlatformAction::PresetRefresh => Some(RuntimePlatformEffect::StoreListPresets),
            PlatformAction::DefaultLoad => self
                .admit_patch_load(action)
                .then_some(RuntimePlatformEffect::StoreLoadDefault),
            PlatformAction::DefaultSave => {
                self.forget_shown_save_failure(&crate::RuntimeOperation::StoreSaveDefault);
                if self.restart_settings.has_pending_patch_write() {
                    self.show_toast("Still saving. Try again in a few seconds.");
                    return Ok(None);
                }
                let payload =
                    match super::system_persistence::SystemPersistenceState::patch_document(self) {
                        Ok(payload) => payload,
                        Err(error) => {
                            self.present_patch_persistence_error(
                                crate::RuntimeOperation::StoreSaveDefault,
                                error,
                            )?;
                            return Ok(None);
                        }
                    };
                if !self.register_default_write(payload.clone(), DefaultSaveScope::Ordinary) {
                    self.show_toast("Still saving. Try again in a few seconds.");
                    return Ok(None);
                }
                Some(RuntimePlatformEffect::StoreSaveDefault {
                    payload,
                    mode: None,
                })
            }
            PlatformAction::SystemSave => {
                self.forget_shown_save_failure(&crate::RuntimeOperation::StoreSaveSystem);
                if self.pending.system_persistence.has_pending_request()
                    || self.pending.system_persistence.has_completed_auto_save()
                    || self.system_apply_pending()
                {
                    self.show_toast("Still saving. Try again in a few seconds.");
                    None
                } else {
                    Some(RuntimePlatformEffect::StoreSaveSystem {
                        payload:
                            super::system_persistence::SystemPersistenceState::document_for_ordinary_save(
                                self,
                            )?,
                    })
                }
            }
            PlatformAction::SystemFactoryReset => {
                if self.pending.system_persistence.has_pending_request()
                    || self.pending.system_persistence.has_completed_auto_save()
                    || self.system_apply_pending()
                {
                    self.show_toast("Still saving. Try again in a few seconds.");
                    None
                } else {
                    self.pending.system_reset_pending = true;
                    Some(RuntimePlatformEffect::StoreResetSystem)
                }
            }
            PlatformAction::SystemLoad => {
                if self.pending.system_persistence.has_pending_request()
                    || self.pending.system_persistence.has_completed_auto_save()
                    || self.system_apply_pending()
                {
                    self.show_toast("Still saving. Try again in a few seconds.");
                    None
                } else {
                    Some(RuntimePlatformEffect::StoreLoadSystem)
                }
            }
            PlatformAction::PresetRenameApply => {
                let name = clean_preset_name(&self.patch_store.preset_draft_name);
                self.patch_store.preset_rename_source.clone().map(|from| {
                    RuntimePlatformEffect::StoreRenamePreset {
                        mode: (from != name && self.patch_store.preset_names.contains(&name))
                            .then_some(crate::PresetSaveMode::Overwrite),
                        from,
                        name,
                    }
                })
            }
            PlatformAction::PresetSaveAs => {
                let name = clean_preset_name(&self.patch_store.preset_draft_name);
                Some(RuntimePlatformEffect::StoreSavePreset {
                    mode: self
                        .patch_store
                        .preset_names
                        .contains(&name)
                        .then_some(crate::PresetSaveMode::Overwrite),
                    payload: portable_patch_payload_for_save(&self.config_payload())?,
                    name,
                    revision: self.config_revision,
                })
            }
            PlatformAction::PresetSaveCurrent => match self.patch_store.current_preset_name.clone()
            {
                Some(name) => Some(RuntimePlatformEffect::StoreSavePreset {
                    name,
                    payload: portable_patch_payload_for_save(&self.config_payload())?,
                    mode: Some(crate::PresetSaveMode::Overwrite),
                    revision: self.config_revision,
                }),
                None => None,
            },
            PlatformAction::SavedCopiesRefresh => Some(RuntimePlatformEffect::StoreListSavedCopies),
            PlatformAction::SavedCopyLoad(name) => self
                .admit_patch_load(action)
                .then(|| RuntimePlatformEffect::StoreLoadSavedCopy { name: name.clone() }),
            PlatformAction::PresetLoad(name) => self
                .admit_patch_load(action)
                .then(|| RuntimePlatformEffect::StoreLoadPreset { name: name.clone() }),
            PlatformAction::PresetDelete(name) => {
                Some(RuntimePlatformEffect::StoreDeletePreset { name: name.clone() })
            }
            PlatformAction::MidiPanic => Some(self.midi_panic_effect()),
            PlatformAction::UsbSdTransferStart => Some(RuntimePlatformEffect::UsbSdTransferStart),
            PlatformAction::UsbSdTransferStop => Some(RuntimePlatformEffect::UsbSdTransferStop),
            PlatformAction::MaintenanceHold => {
                Some(RuntimePlatformEffect::MaintenanceHold { active: true })
            }
            PlatformAction::MaintenanceRelease => {
                Some(RuntimePlatformEffect::MaintenanceHold { active: false })
            }
            PlatformAction::RecordingStartAudio => {
                self.display.transients.set_recording_start_pending(true);
                Some(RuntimePlatformEffect::RecordingStartAudio {
                    max_minutes: self.audio_io.recording_max_minutes,
                })
            }
            PlatformAction::RecordingStartAudioOled => {
                self.display.transients.set_recording_start_pending(true);
                Some(RuntimePlatformEffect::RecordingStartAudioOled {
                    max_minutes: self.audio_io.recording_max_minutes,
                })
            }
            PlatformAction::RecordingStop if !self.display.transients.is_recording() => {
                self.show_toast("No recording to stop");
                None
            }
            PlatformAction::RecordingStop => Some(RuntimePlatformEffect::RecordingStop),
            PlatformAction::SystemInfo => Some(RuntimePlatformEffect::SystemInfoRequest),
            PlatformAction::SystemBackupRestore => {
                Some(RuntimePlatformEffect::UserDataTransferOpen)
            }
            PlatformAction::SystemUpdateCheck => Some(RuntimePlatformEffect::UpdateCheck),
            PlatformAction::SystemUpdateApply => Some(RuntimePlatformEffect::UpdateApply),
            PlatformAction::SystemRollback => Some(RuntimePlatformEffect::Rollback),
            PlatformAction::MidiOutput(id) => {
                Some(RuntimePlatformEffect::MidiSelectOutput { id: id.clone() })
            }
            PlatformAction::MidiInput(id) => {
                Some(RuntimePlatformEffect::MidiSelectInput { id: id.clone() })
            }
            PlatformAction::AudioOutput(id) => {
                Some(RuntimePlatformEffect::AudioSelectOutput { id: id.clone() })
            }
            PlatformAction::BluetoothScan => Some(self.start_bluetooth_scan()),
            PlatformAction::BluetoothToggle(address) => {
                Some(RuntimePlatformEffect::BluetoothDevice {
                    address: address.clone(),
                    action: self.bluetooth_toggle_action(address),
                })
            }
            PlatformAction::BluetoothPair(address) => {
                Some(RuntimePlatformEffect::BluetoothDevice {
                    address: address.clone(),
                    action: RuntimeBluetoothDeviceAction::Pair,
                })
            }
            PlatformAction::BluetoothForget(address) => {
                Some(RuntimePlatformEffect::BluetoothDevice {
                    address: address.clone(),
                    action: RuntimeBluetoothDeviceAction::Forget,
                })
            }
            PlatformAction::PresetRenamePick(_)
            | PlatformAction::FactoryLoad
            | PlatformAction::SystemClearAll
            | PlatformAction::SystemReboot
            | PlatformAction::SystemShutdown
            | PlatformAction::SystemControlsHelp
            | PlatformAction::SystemHardwareTest
            | PlatformAction::SystemConfigureWifi
            | PlatformAction::RestartSaveChoice
            | PlatformAction::RestartSaving
            | PlatformAction::RestartApp
            | PlatformAction::CpuGuardOff
            | PlatformAction::MidiCcLearn(_)
            | PlatformAction::PlayFxMap
            | PlatformAction::FaderTileMap
            | PlatformAction::TriggerProbabilityAssign(_)
            | PlatformAction::DelayStampAssign(_)
            | PlatformAction::NoteStampAssign(_)
            | PlatformAction::ArpPatternAssign(_)
            | PlatformAction::Launch(..)
            | PlatformAction::Signal(_)
            | PlatformAction::SampleAssign { .. }
            | PlatformAction::SampleOpen { .. }
            | PlatformAction::SampleEnter { .. }
            | PlatformAction::SampleUp { .. }
            | PlatformAction::SamplePick { .. }
            | PlatformAction::SampleFavoriteSet { .. }
            | PlatformAction::SampleFavoriteRemove { .. }
            | PlatformAction::DrumAssign { .. }
            | PlatformAction::DrumPreview { .. }
            | PlatformAction::MidiDrumAssign(_)
            | PlatformAction::FactoryInstrumentLoad { .. } => None,
        };
        Ok(effect)
    }

    /// The recovery save of the patch that precedes a reboot, shutdown or app restart.
    pub(super) fn recovery_save_effect(&mut self) -> Result<Option<RuntimePlatformEffect>, String> {
        match super::system_persistence::SystemPersistenceState::patch_document(self) {
            Ok(payload) => Ok(Some(RuntimePlatformEffect::StoreSaveRecovery { payload })),
            Err(error) => {
                self.present_patch_persistence_error(
                    crate::RuntimeOperation::StoreSaveRecovery,
                    error,
                )?;
                Ok(None)
            }
        }
    }
}
