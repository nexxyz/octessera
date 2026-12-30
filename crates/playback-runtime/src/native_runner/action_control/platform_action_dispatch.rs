use super::super::grid_assign::GridAssign;
use super::super::midi_cc_in::MIDI_CC_SLOT_COUNT;
use super::super::midi_results::midi_port_pick_toast;
use super::super::play_pages::{ActivePlayMode, PlayMode};
use super::super::{InstrumentType, NativeRunner, GRID_HEIGHT, LAYER_COUNT};
use crate::native_menu::PlatformAction;
use crate::protocol::RuntimePlatformEffect;

impl NativeRunner {
    /// Runs a platform action: runner-side ones change the runner, the rest become the host
    /// effect `platform_effect_for_action` builds.
    pub(in crate::native_runner) fn execute_platform_action(
        &mut self,
        action: PlatformAction,
    ) -> Result<Option<RuntimePlatformEffect>, String> {
        if let Some(page) = self.performance_view_page_for(&action) {
            self.display.performance_view = false;
            let effect = self.execute_platform_action(action)?;
            self.display.performance_view = !self.menu.open_item_key(&page);
            return Ok(effect);
        }
        if self.preset_limit_refuses_save(&action) {
            return Ok(None);
        }
        match action {
            PlatformAction::RestartSaveChoice | PlatformAction::RestartSaving => Ok(None),
            PlatformAction::RestartApp => self.restart_app_after_save(),
            PlatformAction::CpuGuardOff => {
                self.set_cpu_guard_off();
                Ok(None)
            }
            PlatformAction::PresetRenamePick(name) => {
                self.patch_store.preset_draft_name = name.clone();
                self.patch_store.preset_rename_source = Some(name);
                self.show_preset_catalog();
                Ok(None)
            }
            PlatformAction::PresetSaveCurrent if self.patch_store.current_preset_name.is_none() => {
                self.show_toast("No preset loaded");
                Ok(None)
            }
            PlatformAction::PresetRenameApply
                if self.patch_store.preset_rename_source.is_none() =>
            {
                self.show_toast("No preset picked");
                Ok(None)
            }
            PlatformAction::PresetSaveAs
            | PlatformAction::PresetRenameApply
            | PlatformAction::PresetSaveCurrent => match self.platform_effect_for_action(&action) {
                Err(error) => {
                    self.show_toast(format!("Not saved: {error}"));
                    Ok(None)
                }
                result => result,
            },
            PlatformAction::MidiPanic => {
                // Every key goes, and so do the Arp's and the Delay queues' notes still to come.
                self.drain_all_layer_notes();
                self.let_every_tile_go();
                self.show_toast("MIDI panic sent");
                self.platform_effect_for_action(&action)
            }
            PlatformAction::MidiOutput(ref id) => {
                self.show_toast(midi_port_pick_toast(
                    "MIDI Out",
                    &self.midi_outputs,
                    id.as_deref(),
                ));
                // Held MIDI notes end and bends rest on the port they went out on, before the switch.
                self.release_held_midi_keys();
                self.center_bends_on_old_midi_out();
                if let Some(effect) = self.platform_effect_for_action(&action)? {
                    self.outbox.push_platform_effect(effect);
                }
                Ok(None)
            }
            PlatformAction::MidiInput(ref id) => {
                self.show_toast(midi_port_pick_toast(
                    "MIDI In",
                    &self.midi_inputs,
                    id.as_deref(),
                ));
                // The keys the old port's keyboard holds have no key-up coming.
                self.let_keyboard_go();
                self.platform_effect_for_action(&action)
            }
            PlatformAction::MidiCcLearn(slot) => {
                if slot < MIDI_CC_SLOT_COUNT {
                    self.start_midi_cc_learn(slot);
                }
                Ok(None)
            }
            PlatformAction::SystemControlsHelp => {
                self.open_controls_help();
                Ok(None)
            }
            PlatformAction::Signal(source) => {
                self.open_full_screen_signal(source);
                Ok(None)
            }
            PlatformAction::SystemHardwareTest => {
                self.open_hardware_test();
                Ok(None)
            }
            PlatformAction::SystemInfo => {
                self.open_system_info();
                self.platform_effect_for_action(&action)
            }
            PlatformAction::SystemConfigureWifi => {
                self.open_setup_portal();
                Ok(None)
            }
            PlatformAction::SystemClearAll => {
                if self.admit_patch_load(&action) {
                    self.clear_patch_state()?;
                }
                Ok(None)
            }
            PlatformAction::SystemReboot => self.start_power_action(RuntimePlatformEffect::Reboot),
            PlatformAction::SystemShutdown => {
                self.start_power_action(RuntimePlatformEffect::Shutdown)
            }
            PlatformAction::UsbSdTransferStart => {
                self.stop_cutting_every_sound();
                self.display.help_popup = None;
                self.open_usb_sd_transfer_modal();
                self.platform_effect_for_action(&action)
            }
            PlatformAction::MaintenanceHold => {
                self.show_toast("Live Show Mode: 48h");
                self.platform_effect_for_action(&action)
            }
            PlatformAction::MaintenanceRelease => {
                self.show_toast("Live Show Mode off");
                self.platform_effect_for_action(&action)
            }
            PlatformAction::FactoryLoad => {
                if self.admit_patch_load(&action) {
                    self.begin_factory_load();
                }
                Ok(None)
            }
            PlatformAction::FaderTileMap => {
                self.enter_fader_tile_assign();
                Ok(None)
            }
            PlatformAction::PlayFxMap => {
                self.enter_play_fx_assign();
                Ok(None)
            }
            PlatformAction::SampleAssign {
                instrument_slot,
                sample_slot,
            } => {
                if self
                    .instruments
                    .get(instrument_slot)
                    .is_none_or(|instrument| instrument.kind != InstrumentType::Sampler)
                {
                    return Ok(None);
                }
                if self.select_sample_slot(instrument_slot, sample_slot) {
                    self.rebase_and_recompose_modulation_key(&format!(
                        "instruments.{instrument_slot}.sample.selectedSlot"
                    ));
                    self.mark_fast_autosave_dirty();
                }
                self.grid_assign = Some(GridAssign::Sample {
                    slot: instrument_slot,
                });
                let shown = self.instruments[instrument_slot].selected_sample_slot;
                self.show_toast(format!("S{}: press tiles to assign", shown + 1));
                Ok(None)
            }
            PlatformAction::DrumAssign { slot, voice } => {
                self.enter_drum_assign(slot, voice);
                Ok(None)
            }
            PlatformAction::MidiDrumAssign(slot) => {
                self.enter_midi_drum_assign(slot);
                Ok(None)
            }
            PlatformAction::DrumPreview { slot, voice } => {
                self.preview_drum_voice(slot, voice);
                Ok(None)
            }
            PlatformAction::TriggerProbabilityAssign(layer_index) => {
                self.grid_assign = Some(GridAssign::TriggerProbability(
                    layer_index.min(GRID_HEIGHT - 1),
                ));
                self.show_toast(format!("L{}: press tiles to assign", layer_index + 1));
                Ok(None)
            }
            PlatformAction::DelayStampAssign(layer_index) => {
                let layer_index = layer_index.min(LAYER_COUNT - 1);
                self.grid_assign = Some(GridAssign::DelayStamp(layer_index));
                self.show_toast(format!("L{}: press tiles to assign", layer_index + 1));
                Ok(None)
            }
            PlatformAction::ArpPatternAssign(layer_index) => {
                let layer_index = layer_index.min(LAYER_COUNT - 1);
                self.grid_assign = Some(GridAssign::ArpPattern(layer_index));
                self.show_toast(format!("L{}: press tiles to assign", layer_index + 1));
                Ok(None)
            }
            PlatformAction::Launch(action, layer_index) => {
                self.press_launch(action, layer_index.min(LAYER_COUNT - 1), false)?;
                Ok(None)
            }
            PlatformAction::NoteStampAssign(layer_index) => {
                let layer_index = layer_index.min(LAYER_COUNT - 1);
                self.grid_assign = Some(GridAssign::NoteStamp(layer_index));
                self.show_toast(format!("L{}: press tiles to stamp", layer_index + 1));
                Ok(None)
            }
            PlatformAction::FactoryInstrumentLoad { kind, slot, id } => {
                if let Err(error) = self.load_factory_instrument(kind, slot, &id) {
                    self.show_toast(format!("Factory load rejected: {error}"));
                }
                Ok(None)
            }
            PlatformAction::SampleOpen {
                instrument_slot,
                sample_slot,
                dir,
            } => Ok(Some(self.open_sample_browser(
                instrument_slot,
                sample_slot,
                dir,
            ))),
            PlatformAction::SampleEnter {
                instrument_slot,
                sample_slot,
                dir,
            } => Ok(Some(self.browse_sample_dir(
                instrument_slot,
                sample_slot,
                dir,
            ))),
            PlatformAction::SampleUp {
                instrument_slot,
                sample_slot,
            } => Ok(Some(
                self.browse_sample_parent_dir(instrument_slot, sample_slot),
            )),
            PlatformAction::SamplePick {
                instrument_slot,
                sample_slot,
                path,
            } => {
                self.pick_sample(instrument_slot, sample_slot, path)?;
                Ok(None)
            }
            PlatformAction::SampleFavoriteSet {
                instrument_slot,
                sample_slot,
            } => self.toggle_sample_favourite(instrument_slot, sample_slot, true),
            PlatformAction::SampleFavoriteRemove {
                instrument_slot,
                sample_slot,
            } => self.toggle_sample_favourite(instrument_slot, sample_slot, false),
            PlatformAction::PresetRefresh
            | PlatformAction::PresetLoad(_)
            | PlatformAction::SavedCopiesRefresh
            | PlatformAction::SavedCopyLoad(_)
            | PlatformAction::PresetDelete(_)
            | PlatformAction::DefaultSave
            | PlatformAction::DefaultLoad
            | PlatformAction::SystemSave
            | PlatformAction::SystemLoad
            | PlatformAction::SystemFactoryReset
            | PlatformAction::SystemBackupRestore
            | PlatformAction::SystemUpdateCheck
            | PlatformAction::SystemUpdateApply
            | PlatformAction::SystemRollback
            | PlatformAction::UsbSdTransferStop
            | PlatformAction::RecordingStartAudio
            | PlatformAction::RecordingStartAudioOled
            | PlatformAction::RecordingStop
            | PlatformAction::AudioOutput(_)
            | PlatformAction::BluetoothScan
            | PlatformAction::BluetoothToggle(_)
            | PlatformAction::BluetoothPair(_)
            | PlatformAction::BluetoothForget(_) => self.platform_effect_for_action(&action),
        }
    }

    fn enter_play_fx_assign(&mut self) {
        self.grid_assign = Some(GridAssign::PlayFx);
        self.active_play_mode = ActivePlayMode::Page(PlayMode::Fx);
        self.show_toast(format!(
            "FX {}: press tiles to assign",
            super::super::play_control::play_fx_type_label(&self.play_fx_selected)
        ));
    }

    fn open_setup_portal(&mut self) {
        if self.setup_portal_closing() {
            self.show_toast("Wi-Fi Setup is closing");
            return;
        }
        self.stop_for_setup_portal();
        if !self.wifi_enabled {
            self.wifi_enabled = true;
            self.menu.set_bool_value_for_key("wifi.enabled", true);
            self.mark_system_dirty();
            self.save_system_change();
        }
        self.let_every_tile_go();
        let panic = self.midi_panic_effect();
        self.outbox.push_platform_effect(panic);
        self.outbox
            .push_platform_effect(RuntimePlatformEffect::SetupPortalOpen);
    }
}
