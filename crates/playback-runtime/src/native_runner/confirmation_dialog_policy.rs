use crate::native_menu::{FactoryLoadKind, HelpBoard, NativeMenuAction, PlatformAction};

use super::{clean_preset_name, wrap_help_text, NativeConfirmDialog, NativeRunner};

impl NativeRunner {
    pub(super) fn confirmation_for_action(
        &self,
        action: &NativeMenuAction,
    ) -> Option<NativeConfirmDialog> {
        let instrument_detail = match action {
            NativeMenuAction::CloneInstrument { index } => {
                Some(("Confirm Clone", format!("Clone instrument I{}?", index + 1)))
            }
            NativeMenuAction::ResetInstrument { index } => {
                Some(("Confirm Reset", format!("Reset instrument I{}?", index + 1)))
            }
            NativeMenuAction::TypeDefaults(slot) => {
                let (head, label, content) = self.typed_slot_names(*slot)?;
                Some((
                    "Load Defaults",
                    format!("{head} {label} settings to defaults?{content}"),
                ))
            }
            NativeMenuAction::BehaviorAction(_) | NativeMenuAction::LayerBehaviorAction { .. } => {
                let (layer, action_type) = self.behavior_click(action)?;
                let (label, question) = self.behavior_action_question(layer, &action_type)?;
                return Some(NativeConfirmDialog {
                    title: label,
                    lines: wrap_help_text(question),
                    options: vec!["Cancel".into(), "Confirm".into()],
                    cursor: 0,
                    action: self.bound_click_action(action.clone()),
                    cancel_toast: Some("Canceled".into()),
                    confirm_before_execute: false,
                });
            }
            _ => None,
        };
        if let Some((title, detail)) = instrument_detail {
            return Some(NativeConfirmDialog {
                title: title.into(),
                lines: wrap_help_text(&detail),
                options: vec!["Cancel".into(), "Confirm".into()],
                cursor: 0,
                action: action.clone(),
                cancel_toast: Some("Canceled".into()),
                confirm_before_execute: false,
            });
        }
        let NativeMenuAction::PlatformEffect(platform_action) = action else {
            return None;
        };
        let (title, detail) = if let Some(detail) =
            self.preset_store_confirmation_detail(platform_action)
        {
            detail
        } else {
            match platform_action {
                PlatformAction::FactoryLoad => (
                    "Confirm Load",
                    format!(
                        "Load the factory patch? {} Device settings stay.",
                        self.load_consequence()
                    ),
                ),
                PlatformAction::SystemClearAll => (
                    "Confirm Load",
                    format!(
                        "Load an empty patch? {} Device settings stay.",
                        self.load_consequence()
                    ),
                ),
                PlatformAction::SystemFactoryReset => (
                    "Confirm Reset",
                    "Put device settings back to factory? Patches and presets stay. Then it asks to restart."
                        .into(),
                ),
                PlatformAction::MidiPanic => ("Confirm Panic", "Send MIDI panic?".into()),
                PlatformAction::CpuGuardOff => (
                    "Confirm Off",
                    "CPU Guard off: a heavy patch can overload the audio. Turn it off?".into(),
                ),
                PlatformAction::SystemReboot => (
                    "Confirm Reboot",
                    format!("Reboot Octessera?{}", self.power_consequence()),
                ),
                PlatformAction::SystemShutdown => (
                    "Confirm Shutdown",
                    format!("Shut down Octessera?{}", self.power_consequence()),
                ),
                PlatformAction::UsbSdTransferStart => (
                    "Confirm SD2 Transfer",
                    format!(
                        "Playback stops while your computer has SD2. First stop recording, turn USB Audio off and set MIDI To: {}.",
                        if self.menu.help_board == HelpBoard::Raspberry { "Off" } else { "MIDI Gear" }
                    ),
                ),
                PlatformAction::UsbSdTransferStop => (
                    "Confirm SD2 Transfer",
                    "Eject the SD2 card on your computer first, then stop the transfer.".into(),
                ),
                PlatformAction::SystemHardwareTest => {
                    ("Confirm Hardware Test", "Run the hardware test? Playback stops.".into())
                }
                PlatformAction::SystemConfigureWifi => {
                    return Some(NativeConfirmDialog {
                        title: "Open Wi-Fi Setup".into(),
                        lines: vec![
                            "Playback stops.".into(),
                            "Wi-Fi disconnects.".into(),
                            "Setup may change:".into(),
                            "SSH, hostname,".into(),
                            "and login.".into(),
                        ],
                        options: vec!["Cancel".into(), "Open Portal".into()],
                        cursor: 0,
                        action: action.clone(),
                        cancel_toast: Some("Canceled".into()),
                        confirm_before_execute: false,
                    })
                }
                PlatformAction::MaintenanceHold => {
                    return Some(NativeConfirmDialog {
                        title: "Live Show Mode".into(),
                        lines: vec![
                            "48h: Wi-Fi off,".into(),
                            "so no SSH, updates".into(),
                            "or Wi-Fi setup.".into(),
                            "Housekeeping waits.".into(),
                            "End brings it back.".into(),
                        ],
                        options: vec!["Cancel".into(), "Start".into()],
                        cursor: 0,
                        action: action.clone(),
                        cancel_toast: Some("Canceled".into()),
                        confirm_before_execute: false,
                    })
                }
                PlatformAction::SystemUpdateApply => {
                    ("Confirm Update", "Apply the update now? Octessera restarts. Save your patch first.".into())
                }
                PlatformAction::SystemRollback => (
                    "Confirm Roll Back",
                    "Restart in the version before, normally with its settings and startup patch? Save a preset to keep this patch.".into(),
                ),
                PlatformAction::FactoryInstrumentLoad { kind, slot, id } => {
                    let (title, collection) = match kind {
                        FactoryLoadKind::SynthPreset => ("Confirm Synth", "preset"),
                        FactoryLoadKind::FmPreset => ("Confirm FM", "preset"),
                        FactoryLoadKind::PluckPreset => ("Confirm Plucked", "preset"),
                        FactoryLoadKind::SampleKit => ("Confirm Sampler", "kit"),
                        FactoryLoadKind::DrumKit => ("Confirm Drum", "kit"),
                    };
                    let name = self.menu.action_label(action).unwrap_or_else(|| id.clone());
                    let family = kind.type_label();
                    (title, format!("Load I{} {family} {collection} {name}?", slot + 1))
                }
                _ => return None,
            }
        };
        let options = vec!["Cancel".into(), "Confirm".into()];
        Some(NativeConfirmDialog {
            title: title.into(),
            lines: wrap_help_text(&detail),
            options,
            cursor: 0,
            action: action.clone(),
            cancel_toast: Some("Canceled".into()),
            confirm_before_execute: false,
        })
    }

    /// Where the recovery save that Reboot and Shutdown run keeps an unsaved patch; nothing with
    /// Auto Save on, as they write the default patch first.
    fn power_consequence(&self) -> &'static str {
        if self.config_dirty && !self.owes_default_autosave() {
            " Unsaved changes stay in Maintenance > Saved Copies > Recovery Copy."
        } else {
            ""
        }
    }

    fn load_consequence(&self) -> &'static str {
        if self.auto_save_default {
            "It replaces your saved patch. Save As first to keep it."
        } else {
            "Unsaved changes are lost."
        }
    }

    fn preset_store_confirmation_detail(
        &self,
        action: &PlatformAction,
    ) -> Option<(&'static str, String)> {
        if self.patch_store.preset_save_past_limit(action) {
            return None;
        }
        match action {
            PlatformAction::PresetSaveAs => {
                let name = clean_preset_name(&self.patch_store.preset_draft_name);
                let verb = if self.patch_store.preset_names.contains(&name) {
                    "Overwrite"
                } else {
                    "Save"
                };
                Some(("Confirm Save", format!("{verb} preset {name}?")))
            }
            PlatformAction::PresetSaveCurrent => Some((
                "Confirm Save",
                format!(
                    "Overwrite preset {}?",
                    self.patch_store.current_preset_name.as_ref()?
                ),
            )),
            PlatformAction::PresetRenameApply => {
                let from = self.patch_store.preset_rename_source.as_ref()?;
                let to = clean_preset_name(&self.patch_store.preset_draft_name);
                let detail = if to != *from && self.patch_store.preset_names.contains(&to) {
                    format!("Overwrite preset {to} with {from}?")
                } else {
                    format!("Rename {from} to {to}?")
                };
                Some(("Confirm Rename", detail))
            }
            PlatformAction::DefaultSave => Some(("Confirm Save", "Save current patch?".into())),
            PlatformAction::DefaultLoad => Some((
                "Confirm Load",
                if self.auto_save_default {
                    "Load saved patch? Auto Save is on, so there's nothing older to go back to."
                        .into()
                } else {
                    format!("Load saved patch? {}", self.load_consequence())
                },
            )),
            PlatformAction::SystemSave => Some(("Confirm Save", "Save System settings?".into())),
            PlatformAction::SystemLoad => Some(("Confirm Load", "Load System settings?".into())),
            PlatformAction::PresetLoad(name) => Some((
                "Confirm Load",
                format!("Load preset {name}? {}", self.load_consequence()),
            )),
            PlatformAction::SavedCopyLoad(name) => Some((
                "Confirm Load",
                format!(
                    "Load {}? {}",
                    self.saved_copy_label(name),
                    self.load_consequence()
                ),
            )),
            PlatformAction::PresetDelete(name) => {
                Some(("Confirm Delete", format!("Delete preset {name}?")))
            }
            _ => None,
        }
    }
}
