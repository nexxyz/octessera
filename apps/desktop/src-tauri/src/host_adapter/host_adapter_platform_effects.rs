use super::{host_adapter_recording, AppExit, DesktopPlaybackHostAdapter};
use crate::audio_thread::OutputRequest;
use crate::desktop_platform_service::DesktopPlatformServiceKind;
use crate::midi;
use playback_runtime::{
    midi_panic_status, midi_port_status, recording_left_unfinished, HostAdapter, HostMessage,
    MidiPortDirection, RuntimeAdapterError, RuntimeOperation, RuntimePlatformEffect,
    RuntimePlatformRequest, RuntimeSetupPortalErrorCode, RuntimeSetupPortalPhase,
    RuntimeSetupPortalStatus, RuntimeStoreResult, RuntimeUserDataTransferPhase,
    RuntimeUserDataTransferStatus, RECORDING_LEFT_POPUP,
};
use std::process::Command;
use std::time::Duration;

const RELEASES_URL: &str = "https://github.com/nexxyz/octessera/releases";

/// Lets the UI draw the last picture before the app closes.
pub(super) const LAST_PICTURE: Duration = Duration::from_millis(150);

impl DesktopPlaybackHostAdapter {
    pub(super) fn handle_runtime_platform_effect(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        let effect = &request.effect;
        match effect {
            RuntimePlatformEffect::StoreListPresets => {
                let names = self.list_preset_names()?;
                Ok(vec![HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::ListPresetsResult { names },
                }])
            }
            RuntimePlatformEffect::StoreLoadPreset { name } => {
                Ok(self.load_preset_result(request, name))
            }
            RuntimePlatformEffect::StoreListSavedCopies => Ok(vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::ListSavedCopiesResult {
                    copies: store_files::saved_copies(&self.store_dir),
                },
            }]),
            RuntimePlatformEffect::StoreLoadSavedCopy { name } => {
                Ok(self.load_saved_copy_result(request, name))
            }
            RuntimePlatformEffect::StoreSavePreset {
                name,
                payload,
                mode,
                ..
            } => {
                if mode.is_none() && self.preset_exists(name)? {
                    return Ok(vec![HostMessage::RuntimeResult {
                        result: request.identified_answer(
                            request.failure_result(format!(
                                "Save {name} failed: preset already exists"
                            )),
                        ),
                    }]);
                }
                if let Err(refusal) = self.check_patch_before_write(payload) {
                    return Ok(vec![super::host_adapter_store::refused_write(
                        request,
                        refusal,
                        &format!("Save {name}"),
                    )]);
                }
                let replaced_case_variant = self.save_preset_payload(name, payload)?;
                self.with_preset_list_after_case_overwrite(
                    RuntimeStoreResult::SavePresetResult {
                        name: name.clone(),
                        outcome: "created".to_string(),
                    },
                    replaced_case_variant,
                )
            }
            RuntimePlatformEffect::StoreRenamePreset { from, name, mode } => {
                if from == name {
                    return Ok(vec![HostMessage::RuntimeResult {
                        result: RuntimeStoreResult::RenamePresetResult {
                            from: from.clone(),
                            name: name.clone(),
                        },
                    }]);
                }
                let taken = if mode.is_none() {
                    self.rename_target_taken(from, name)
                } else {
                    Ok(false)
                };
                let renamed = match taken {
                    Ok(true) => Err("preset already exists".to_string()),
                    Ok(false) => self.rename_preset_payload(from, name),
                    Err(error) => Err(error),
                }
                .map_err(|error| format!("Rename {from} failed: {error}"));
                let replaced_case_variant = match renamed {
                    Ok(replaced) => replaced,
                    Err(message) => {
                        return Ok(vec![HostMessage::RuntimeResult {
                            result: request.identified_answer(request.failure_result(message)),
                        }]);
                    }
                };
                self.with_preset_list_after_case_overwrite(
                    RuntimeStoreResult::RenamePresetResult {
                        from: from.clone(),
                        name: name.clone(),
                    },
                    replaced_case_variant,
                )
            }
            RuntimePlatformEffect::StoreDeletePreset { name } => {
                let ok = self.delete_preset_payload(name)?;
                Ok(vec![HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::DeletePresetResult {
                        name: name.clone(),
                        ok,
                    },
                }])
            }
            RuntimePlatformEffect::StoreLoadDefault => Ok(self.load_default_result(request)?),
            RuntimePlatformEffect::StoreSaveDefault { payload, mode } => {
                Ok(self.save_default_result(request, payload, *mode)?)
            }
            RuntimePlatformEffect::StoreLoadSystem => Ok(self.load_system_result(request)),
            RuntimePlatformEffect::StoreResetSystem => Ok(self.reset_system_result(request)),
            RuntimePlatformEffect::StoreSaveSystem { payload } => Ok(self
                .enqueue_platform_service_request(
                    request,
                    DesktopPlatformServiceKind::SaveSystem {
                        store_dir: self.store_dir.clone(),
                        payload: payload.clone(),
                    },
                )),
            RuntimePlatformEffect::StoreSaveBackup { payload } => {
                if let Err(refusal) = self.check_patch_before_write(payload) {
                    return Ok(vec![super::host_adapter_store::refused_write(
                        request,
                        refusal,
                        "Save backup",
                    )]);
                }
                self.save_backup_payload(payload)?;
                Ok(vec![HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::SaveBackupResult { ok: true },
                }])
            }
            RuntimePlatformEffect::StoreSaveRecovery { payload } => {
                self.save_recovery_payload(payload)?;
                Ok(vec![HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::SaveRecoveryResult { ok: true },
                }])
            }
            RuntimePlatformEffect::RecordingStartAudio { .. }
            | RuntimePlatformEffect::RecordingStartAudioOled { .. }
            | RuntimePlatformEffect::RecordingStop => Ok(host_adapter_recording::handle_effect(
                &self.audio.recording,
                request,
            )?
            .into_iter()
            .map(|result| HostMessage::RuntimeResult { result })
            .collect()),
            RuntimePlatformEffect::UsbSdTransferStart
            | RuntimePlatformEffect::UsbSdTransferStop => Ok(vec![HostMessage::RuntimeResult {
                result: request.unsupported_result("USB SD2 transfer is Pi-only".into()),
            }]),
            RuntimePlatformEffect::MaintenanceHold { .. } => Ok(vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::StoreError {
                    message: "This setting is board-only".into(),
                },
            }]),
            RuntimePlatformEffect::AudioCommand { command } => {
                self.handle_audio_command(command)?;
                Ok(vec![])
            }
            RuntimePlatformEffect::MidiListOutputsRequest => Ok(self
                .enqueue_platform_service_request(
                    request,
                    DesktopPlatformServiceKind::MidiListOutputs,
                )),
            RuntimePlatformEffect::MidiListInputsRequest => Ok(self
                .enqueue_platform_service_request(
                    request,
                    DesktopPlatformServiceKind::MidiListInputs,
                )),
            RuntimePlatformEffect::SystemInfoRequest => Ok(self
                .enqueue_platform_service_request(request, DesktopPlatformServiceKind::SystemInfo)),
            RuntimePlatformEffect::SetupPortalOpen => Ok(vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::SetupPortalStatus {
                    status: RuntimeSetupPortalStatus {
                        phase: RuntimeSetupPortalPhase::Unsupported,
                        disposition: None,
                        portal_suffix: None,
                        portal_passphrase: None,
                        reboot_required: false,
                        error_code: Some(RuntimeSetupPortalErrorCode::Unsupported),
                    },
                }
                .with_identity(request.request_id.clone(), request.revision),
            }]),
            RuntimePlatformEffect::SetupPortalClose => Ok(vec![]),
            RuntimePlatformEffect::UserDataTransferOpen => Ok(vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::UserDataTransferStatus {
                    status: RuntimeUserDataTransferStatus {
                        phase: RuntimeUserDataTransferPhase::Unsupported,
                        url: None,
                        code: None,
                        expires_in_seconds: None,
                    },
                }
                .with_identity(request.request_id.clone(), request.revision),
            }]),
            RuntimePlatformEffect::UserDataTransferClose => Ok(vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::UserDataTransferStatus {
                    status: RuntimeUserDataTransferStatus {
                        phase: RuntimeUserDataTransferPhase::Closed,
                        url: None,
                        code: None,
                        expires_in_seconds: None,
                    },
                }
                .with_identity(request.request_id.clone(), request.revision),
            }]),
            RuntimePlatformEffect::MidiSelectOutput { id } => {
                let result = midi::select_output(id.clone(), &mut self.midi_out);
                self.selected_midi_output_id = id.clone();
                self.midi_output_missing = result == Ok(false);
                Ok(vec![self.midi_selection_status(
                    result,
                    MidiPortDirection::Out,
                    true,
                )])
            }
            RuntimePlatformEffect::MidiSelectInput { id } => {
                self.selected_midi_input_id = id.clone();
                Ok(vec![self.connect_selected_midi_input()])
            }
            RuntimePlatformEffect::AudioOutputsRequest => {
                self.audio.request_output(OutputRequest::List);
                Ok(vec![])
            }
            RuntimePlatformEffect::AudioSelectOutput { id } => {
                self.audio.request_output(OutputRequest::Pick(id.clone()));
                Ok(vec![])
            }
            RuntimePlatformEffect::MidiPanic => {
                self.silence_internal_audio()?;
                let result = self
                    .panic_external_midi()
                    .map_err(|error| error.facts.message.unwrap_or_default());
                Ok(vec![HostMessage::RuntimeResult {
                    result: midi_panic_status(
                        result,
                        (
                            self.selected_midi_output_id.clone(),
                            self.selected_midi_input_id.clone(),
                        ),
                    ),
                }])
            }
            RuntimePlatformEffect::Reboot
            | RuntimePlatformEffect::RestartApp
            | RuntimePlatformEffect::Shutdown => {
                if let Err(error) = self.silence_internal_audio() {
                    eprintln!("exit silence failed: {error}");
                }
                if let Err(error) = self.panic_external_midi() {
                    eprintln!("exit MIDI panic failed: {error}");
                }
                let (result, shown_for) =
                    match host_adapter_recording::finalize_for_shutdown(&self.audio.recording) {
                        Ok(result) => (result, LAST_PICTURE),
                        Err(error) => (
                            Some(RuntimeStoreResult::RuntimeFailure {
                                error: recording_left_unfinished(&error),
                            }),
                            RECORDING_LEFT_POPUP,
                        ),
                    };
                let exit = if effect == &RuntimePlatformEffect::Shutdown {
                    AppExit::Quit
                } else {
                    AppExit::Relaunch
                };
                self.app_exit = Some((exit, shown_for));
                Ok(result
                    .into_iter()
                    .map(|result| HostMessage::RuntimeResult { result })
                    .collect())
            }
            RuntimePlatformEffect::UpdateCheck => Ok(vec![HostMessage::RuntimeResult {
                result: open_releases_page(),
            }]),
            RuntimePlatformEffect::ApplyDeviceConfig { .. } => {
                Ok(vec![HostMessage::RuntimeResult {
                    result: request.unsupported_result("USB and HDMI apply is Pi-only".into()),
                }])
            }
            RuntimePlatformEffect::BluetoothScan { .. }
            | RuntimePlatformEffect::BluetoothDevice { .. } => {
                Ok(vec![HostMessage::RuntimeResult {
                    result: request.unsupported_result("Bluetooth is Pi-only".into()),
                }])
            }
            RuntimePlatformEffect::UpdateApply => Ok(vec![HostMessage::RuntimeResult {
                result: request.unsupported_result(
                    "Desktop update apply is unsupported; use the releases page".into(),
                ),
            }]),
            RuntimePlatformEffect::Rollback => Ok(vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::StoreError {
                    message: "Desktop rollback is unsupported".into(),
                },
            }]),
            RuntimePlatformEffect::SampleListRequest {
                instrument_slot,
                sample_slot,
                dir,
            } => Ok(self.enqueue_platform_service_request(
                request,
                DesktopPlatformServiceKind::SampleList {
                    instrument_slot: *instrument_slot,
                    sample_slot: *sample_slot,
                    dir: dir.clone(),
                },
            )),
        }
    }

    /// A save or rename that replaced a preset differing only in case also sends the new list.
    fn with_preset_list_after_case_overwrite(
        &self,
        result: RuntimeStoreResult,
        replaced_case_variant: bool,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        let mut results = vec![HostMessage::RuntimeResult { result }];
        if replaced_case_variant {
            results.push(HostMessage::RuntimeResult {
                result: RuntimeStoreResult::ListPresetsResult {
                    names: self.list_preset_names()?,
                },
            });
        }
        Ok(results)
    }

    /// The status of Notes In port `id`, which the input watch opened again after its device was
    /// unplugged or plugged back in, unless another port was picked since.
    pub(crate) fn midi_input_reconnected(
        &mut self,
        id: &str,
        connected: Result<bool, String>,
    ) -> Option<HostMessage> {
        if self.selected_midi_input_id.as_deref() != Some(id) {
            return None;
        }
        self.midi_input_missing = connected == Ok(false);
        Some(self.midi_selection_status(connected, MidiPortDirection::In, false))
    }

    /// Connects the picked MIDI Out again when the outputs `listed` show its device unplugged or
    /// back, as the boards do; None when nothing about it changed.
    pub(crate) fn midi_outputs_listed(&mut self, listed: &[String]) -> Option<HostMessage> {
        let id = self.selected_midi_output_id.clone()?;
        if listed.contains(&id) != self.midi_output_missing {
            return None;
        }
        let result = midi::select_output(Some(id), &mut self.midi_out);
        self.midi_output_missing = result == Ok(false);
        Some(self.midi_selection_status(result, MidiPortDirection::Out, false))
    }

    fn connect_selected_midi_input(&mut self) -> HostMessage {
        let result = midi::select_input(
            self.selected_midi_input_id.clone(),
            &self.midi_in,
            &self.midi_in_handler,
        );
        self.midi_input_missing = result == Ok(false);
        self.midi_selection_status(result, MidiPortDirection::In, true)
    }

    /// Like the boards: a remembered port that is not plugged in stays selected, reported as
    /// not connected rather than as an error; `answers_pick` for a pick's answer.
    fn midi_selection_status(
        &self,
        connected: Result<bool, String>,
        port: MidiPortDirection,
        answers_pick: bool,
    ) -> HostMessage {
        let missing = match port {
            MidiPortDirection::Out => self.midi_output_missing,
            MidiPortDirection::In => self.midi_input_missing,
        };
        HostMessage::RuntimeResult {
            result: midi_port_status(
                port,
                connected.err(),
                missing,
                (
                    self.selected_midi_output_id.clone(),
                    self.selected_midi_input_id.clone(),
                ),
                answers_pick,
            ),
        }
    }
}

fn open_releases_page() -> RuntimeStoreResult {
    let result = if cfg!(target_os = "windows") {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", "", RELEASES_URL]);
        #[cfg(target_os = "windows")]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        command.status()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(RELEASES_URL).status()
    } else {
        Command::new("xdg-open").arg(RELEASES_URL).status()
    };

    match result {
        Ok(status) if status.success() => RuntimeStoreResult::OperationSucceeded {
            operation: RuntimeOperation::RuntimeDispatch,
            request_id: None,
            revision: None,
        },
        Ok(status) => RuntimeStoreResult::StoreError {
            message: format!("Open releases page failed: {status}"),
        },
        Err(error) => RuntimeStoreResult::StoreError {
            message: format!("Open releases page failed: {error}"),
        },
    }
}
