use super::{host_adapter_recording, DesktopPlaybackHostAdapter};
use crate::desktop_platform_service::DesktopPlatformServiceKind;
use crate::midi;
use playback_runtime::{
    HostAdapter, HostMessage, RuntimeAdapterError, RuntimeErrorCode, RuntimeErrorDomain,
    RuntimeErrorFacts, RuntimeOperation, RuntimePlatformEffect, RuntimePlatformRequest,
    RuntimeSetupPortalErrorCode, RuntimeSetupPortalPhase, RuntimeSetupPortalStatus,
    RuntimeStoreResult, RuntimeUserDataTransferPhase, RuntimeUserDataTransferStatus,
};
use std::process::Command;

const RELEASES_URL: &str = "https://github.com/nexxyz/octessera/releases";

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
            RuntimePlatformEffect::StoreSavePreset {
                name,
                payload,
                mode,
                ..
            } => {
                if mode.is_none() && self.preset_exists(name)? {
                    return Ok(vec![HostMessage::RuntimeResult {
                        result: RuntimeStoreResult::RuntimeFailure {
                            error: RuntimeErrorFacts::new(
                                RuntimeErrorDomain::Storage,
                                RuntimeErrorCode::OperationFailed,
                                RuntimeOperation::StoreSavePreset,
                                Some(format!("Save {name} failed: preset already exists")),
                            )
                            .with_preset_name(Some(name.clone())),
                        },
                    }]);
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
                let refused = mode.is_none() && self.rename_target_taken(from, name)?;
                let renamed = if refused {
                    Err(format!("Rename {from} failed: {name} already exists"))
                } else {
                    self.rename_preset_payload(from, name)
                };
                let replaced_case_variant = match renamed {
                    Ok(replaced) => replaced,
                    Err(message) => {
                        return Ok(vec![HostMessage::RuntimeResult {
                            result: RuntimeStoreResult::RuntimeFailure {
                                error: request.effect.failure_facts(message),
                            },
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
                result: RuntimeStoreResult::RuntimeFailure {
                    error: request.unsupported_facts("USB SD2 transfer is Pi-only".into()),
                },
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
                Ok(vec![self.midi_selection_status(result)])
            }
            RuntimePlatformEffect::MidiSelectInput { id } => {
                self.selected_midi_input_id = id.clone();
                Ok(vec![self.connect_selected_midi_input()])
            }
            RuntimePlatformEffect::MidiPanic => {
                let audio_error = self.silence_internal_audio().err();
                let midi_error = self.panic_external_midi().err();
                if let Some(error) = audio_error.or(midi_error) {
                    return Err(error);
                }
                Ok(vec![HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::MidiStatus {
                        ok: true,
                        message: Some("Panic sent".into()),
                        selected_out_id: self.selected_midi_output_id.clone(),
                        selected_in_id: self.selected_midi_input_id.clone(),
                    },
                }])
            }
            RuntimePlatformEffect::Reboot | RuntimePlatformEffect::Shutdown => {
                let recording_result =
                    host_adapter_recording::finalize_for_shutdown(&self.audio.recording, request)?;
                self.shutdown_requested = true;
                Ok(recording_result
                    .into_iter()
                    .map(|result| HostMessage::RuntimeResult { result })
                    .collect())
            }
            RuntimePlatformEffect::UpdateCheck => Ok(vec![HostMessage::RuntimeResult {
                result: open_releases_page(),
            }]),
            RuntimePlatformEffect::RestartApp => Ok(vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::RuntimeFailure {
                    error: request.unsupported_facts("App restart is Pi-only".into()),
                },
            }]),
            RuntimePlatformEffect::ApplyDeviceConfig { .. } => {
                Ok(vec![HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::RuntimeFailure {
                        error: request.unsupported_facts("USB and HDMI apply is Pi-only".into()),
                    },
                }])
            }
            RuntimePlatformEffect::BluetoothScan { .. }
            | RuntimePlatformEffect::BluetoothDevice { .. } => {
                Ok(vec![HostMessage::RuntimeResult {
                    result: RuntimeStoreResult::RuntimeFailure {
                        error: request.unsupported_facts("Bluetooth is Pi-only".into()),
                    },
                }])
            }
            RuntimePlatformEffect::UpdateApply => Ok(vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::RuntimeFailure {
                    error: request.unsupported_facts(
                        "Desktop update apply is unsupported; use the releases page".into(),
                    ),
                },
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
        Some(self.midi_selection_status(connected))
    }

    fn connect_selected_midi_input(&mut self) -> HostMessage {
        let result = midi::select_input(
            self.selected_midi_input_id.clone(),
            &self.midi_in,
            &self.midi_in_handler,
        );
        self.midi_input_missing = result == Ok(false);
        self.midi_selection_status(result)
    }

    /// Like the boards: a remembered port that is not plugged in stays selected, reported as
    /// not connected rather than as an error.
    fn midi_selection_status(&self, connected: Result<bool, String>) -> HostMessage {
        let (ok, message) = match connected {
            Err(error) => (false, Some(error)),
            Ok(_) if self.midi_output_missing || self.midi_input_missing => {
                (true, Some("not connected".to_string()))
            }
            Ok(_) => (true, None),
        };
        HostMessage::RuntimeResult {
            result: RuntimeStoreResult::MidiStatus {
                ok,
                message,
                selected_out_id: self.selected_midi_output_id.clone(),
                selected_in_id: self.selected_midi_input_id.clone(),
            },
        }
    }
}

fn open_releases_page() -> RuntimeStoreResult {
    let result = if cfg!(target_os = "windows") {
        Command::new("cmd")
            .args(["/C", "start", "", RELEASES_URL])
            .status()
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
