use crate::protocol::{HostMessage, RunnerMessage, RuntimePlatformRequest, RuntimeStoreResult};
use std::time::Instant;

use super::{DeviceInput, NativePendingState, NativeRunner, RuntimeTransportState};

impl NativeRunner {
    pub(super) fn with_flag<T>(
        &mut self,
        flag: fn(&mut NativePendingState) -> &mut bool,
        run: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = std::mem::replace(flag(&mut self.pending), true);
        let result = run(self);
        *flag(&mut self.pending) = previous;
        result
    }

    pub(crate) fn send_system_store_result_music_first(
        &mut self,
        message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        self.with_flag(
            |pending| &mut pending.external_autosave_deferred,
            |runner| <Self as super::CoreRunner>::send_system_store_result(runner, message),
        )
    }

    pub(crate) fn send_store_result_handoff_music_first(
        &mut self,
        message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>, bool), String> {
        self.with_flag(
            |pending| &mut pending.external_autosave_deferred,
            |runner| <Self as super::CoreRunner>::send_store_result_handoff(runner, message),
        )
    }

    pub fn send_music_first(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        self.with_flag(
            |pending| &mut pending.external_autosave_deferred,
            |runner| runner.send_music_first_scoped(message),
        )
    }

    fn send_music_first_scoped(
        &mut self,
        message: HostMessage,
    ) -> Result<Vec<RunnerMessage>, String> {
        let deferred_persistence_result = !self.restart_settings.is_saving()
            && matches!(&message, HostMessage::RuntimeResult { result }
                if is_successful_manual_save_result(self, result));
        let supported_music_input = matches!(
            &message,
            HostMessage::TransportPulseStep { .. }
                | HostMessage::MidiRealtimeClock { .. }
                | HostMessage::MidiNote { .. }
                | HostMessage::MidiControlChange { .. }
                | HostMessage::DeviceInput { .. }
        );
        // The clock bytes behind an external Start are stamped from their arrival, so the
        // Start must not hold them up with a full presentation.
        let external_start = matches!(
            &message,
            HostMessage::MidiRealtimeStart | HostMessage::MidiRealtimeContinue
        );
        if (self.transport.transport != RuntimeTransportState::Playing && !external_start)
            || self.display.runtime_error_presentation.is_some()
            || !(supported_music_input || external_start || deferred_persistence_result)
            || matches!(&message, HostMessage::DeviceInput { input, .. }
                if !matches!(input.get("type").and_then(serde_json::Value::as_str),
                    Some("encoder_turn" | "encoder_press" | "grid_press" | "grid_release"
                        | "button_a" | "button_s" | "button_shift" | "button_fn" | "button_combined_modifier")))
        {
            return <Self as super::CoreRunner>::send(self, message)
                .map(order_terminal_presentation);
        }
        if let HostMessage::DeviceInput {
            input,
            request_snapshot: Some(false),
        } = &message
        {
            if input.get("type").and_then(serde_json::Value::as_str) != Some("encoder_turn")
                || input.get("delta").and_then(serde_json::Value::as_i64) != Some(0)
            {
                self.display.transients.mark_presentation_due();
            }
        }
        self.with_flag(
            |pending| &mut pending.presentation_deferred,
            |runner| <Self as super::CoreRunner>::send(runner, message),
        )
        .map(order_terminal_presentation)
    }

    pub(super) fn require_synchronous_action_presentation(&mut self) {
        self.pending.presentation_deferred = false;
        self.pending.suppress_snapshot_response = false;
    }

    fn send_device_input(
        &mut self,
        input: serde_json::Value,
        request_snapshot: Option<bool>,
    ) -> Result<Vec<RunnerMessage>, String> {
        let input = serde_json::from_value::<DeviceInput>(input).unwrap_or(DeviceInput::Other);
        if request_snapshot.unwrap_or(true) {
            return self.handle_device_input(input);
        }
        self.with_flag(
            |pending| &mut pending.suppress_snapshot_response,
            |runner| runner.handle_device_input(input),
        )
    }

    fn send_presented_runtime_error_input(
        &mut self,
        input: serde_json::Value,
    ) -> Result<Vec<RunnerMessage>, String> {
        let input = serde_json::from_value::<DeviceInput>(input).unwrap_or(DeviceInput::Other);
        self.handle_presented_runtime_error_input(input)
    }
}

fn is_successful_manual_save_result(runner: &NativeRunner, result: &RuntimeStoreResult) -> bool {
    let RuntimeStoreResult::Identified {
        result,
        request_id,
        revision: Some(revision),
    } = result
    else {
        return false;
    };
    match result.as_ref() {
        RuntimeStoreResult::SaveDefaultResult { ok: true, .. } => runner
            .restart_settings
            .native_write_matches(request_id, *revision),
        RuntimeStoreResult::SavePresetResult { name, .. }
        | RuntimeStoreResult::RenamePresetResult { name, .. } => {
            runner.native_preset_write_matches(request_id, *revision, name)
        }
        RuntimeStoreResult::SaveBackupResult { ok: true } => true,
        _ => false,
    }
}

fn order_terminal_presentation(mut messages: Vec<RunnerMessage>) -> Vec<RunnerMessage> {
    let Some(terminal) = messages.iter().position(|message| matches!(message,
        RunnerMessage::PlatformEffects { effects } if effects.iter().any(|effect| matches!(effect,
            crate::RuntimePlatformEffect::Shutdown
                | crate::RuntimePlatformEffect::Reboot
                | crate::RuntimePlatformEffect::RestartApp))
    )) else { return messages; };
    let Some(snapshot) = messages.iter().position(|message| {
        matches!(message,
            RunnerMessage::Snapshot { snapshot } if snapshot["display"]["splash"] == "shutdown"
        )
    }) else {
        return messages;
    };
    if terminal < snapshot {
        let effect = messages.remove(terminal);
        messages.insert(snapshot, effect);
    }
    messages
}

impl super::CoreRunner for NativeRunner {
    fn lfo_sub_pulse_due(&self) -> bool {
        NativeRunner::lfo_sub_pulse_due(self)
    }

    fn drain_before_config_load(&mut self, message: &HostMessage) -> Vec<RunnerMessage> {
        NativeRunner::drain_before_config_load(self, message)
    }

    fn internal_audio_silenced(&mut self) {
        self.display.transients.end_sample_preview();
    }

    fn take_audio_overload_rearm(&mut self) -> bool {
        NativeRunner::take_audio_overload_rearm(self)
    }

    fn register_platform_request(&mut self, request: &RuntimePlatformRequest) {
        match &request.effect {
            crate::RuntimePlatformEffect::UsbSdTransferStart => {
                let id = request.request_id.clone();
                if let Some(modal) = self.display.usb_sd_transfer_modal.as_mut() {
                    modal.start_request = Some(id.clone());
                }
                self.display.usb_sd_transfer_starts.push(id);
            }
            crate::RuntimePlatformEffect::AudioCommand {
                command: crate::RuntimeAudioCommand::SamplePreview { .. },
            } => self.display.usb_sd_transfer_starts.clear(),
            _ => {}
        }
        if request.operation() == crate::RuntimeOperation::StoreSaveDefault {
            self.register_default_write_request(&request.request_id, request.revision);
        }
        let apply_scope = if request.operation() == crate::RuntimeOperation::StoreSaveSystem {
            self.restart_settings
                .pending_write_scope()
                .filter(|scope| scope.is_restart())
        } else {
            None
        };
        if request.operation() == crate::RuntimeOperation::StoreLoadDefault {
            if self.restore_rehydration_pending() {
                self.register_restore_patch_request(request);
            } else {
                self.pending.pending_default_load_request =
                    Some((request.request_id.clone(), request.revision));
            }
        }
        if apply_scope.is_some() {
            let expected = self
                .restart_settings
                .pending_write_payload()
                .expect("System Apply has a captured payload");
            let crate::RuntimePlatformEffect::StoreSaveSystem { payload } = &request.effect else {
                return;
            };
            if payload != expected.as_ref() {
                return;
            }
            self.register_default_write_request(&request.request_id, request.revision);
        }
        self.pending
            .system_persistence
            .register_request(request, apply_scope);
    }

    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        if matches!(&message, HostMessage::RuntimeResult { result }
            if super::store::is_system_store_operation(&result.operation()))
        {
            return <Self as super::CoreRunner>::send_system_store_result(self, message)
                .map(|(messages, _)| messages);
        }
        if matches!(&message, HostMessage::RuntimeResult { result }
            if result.operation() == crate::RuntimeOperation::StoreLoadDefault)
        {
            return <Self as super::CoreRunner>::send_store_result_handoff(self, message)
                .map(|(messages, _, _)| messages);
        }
        let flush_time = Instant::now();
        self.play_past_the_menu(|runner| runner.advance_xy_smoothing_at(flush_time))?;
        let presented_error_input =
            matches!(&message, HostMessage::PresentedRuntimeErrorInput { .. });
        let grid_owner = self.grid_owner();
        let mut messages = if self.plays_past_the_menu(&message) {
            self.play_past_the_menu(|runner| runner.handle_message(message))
        } else {
            self.catch_up_menu();
            self.handle_message(message)
        }?;
        if presented_error_input {
            return Ok(messages);
        }
        if self.pending.presentation_deferred {
            messages.extend(self.flush_deferred_menu_apply_music_first(flush_time)?);
        } else {
            messages.extend(self.flush_deferred_menu_apply_at(flush_time)?);
        }
        messages.extend(self.release_taken_tiles_since(grid_owner)?);
        self.append_runtime_config_if_changed(&mut messages);
        Ok(messages)
    }

    fn send_system_store_result(
        &mut self,
        message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        let HostMessage::RuntimeResult { result } = message else {
            return Err("System store handoff requires a runtime result".into());
        };
        let had_runtime_error = self.display.runtime_error_presentation.is_some();
        let save_flash_serial = self.display.auto_save_flash_serial;
        let grid_owner = self.grid_owner();
        self.catch_up_menu();
        let accepted = self.apply_system_store_result(result)?;
        let Some(accepted) = accepted else {
            return Ok((Vec::new(), None));
        };
        let messages =
            self.store_result_handoff_messages(had_runtime_error, save_flash_serial, grid_owner)?;
        Ok((messages, Some(accepted)))
    }

    fn send_store_result_handoff(
        &mut self,
        message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>, bool), String> {
        let result = match message {
            HostMessage::RuntimeResult { result } => result,
            message => return self.send(message).map(|messages| (messages, None, false)),
        };
        let operation = result.operation();
        if super::store::is_system_store_operation(&operation) {
            let (messages, accepted) = <Self as super::CoreRunner>::send_system_store_result(
                self,
                HostMessage::RuntimeResult { result },
            )?;
            return Ok((messages, accepted, false));
        }
        if operation != crate::RuntimeOperation::StoreLoadDefault {
            return self
                .send(HostMessage::RuntimeResult { result })
                .map(|messages| (messages, None, false));
        }

        let had_runtime_error = self.display.runtime_error_presentation.is_some();
        let save_flash_serial = self.display.auto_save_flash_serial;
        let grid_owner = self.grid_owner();
        self.catch_up_menu();
        let restore_patch_result = self.routes_restore_patch_result(
            restore_result_request_id(&result),
            restore_result_revision(&result),
        );
        if restore_patch_result {
            let Some((accepted, rehydration_accepted)) =
                self.apply_restored_patch_result(result)?
            else {
                return Ok((Vec::new(), None, false));
            };
            let messages = self.store_result_handoff_messages(
                had_runtime_error,
                save_flash_serial,
                grid_owner,
            )?;
            return Ok((messages, Some(accepted), rehydration_accepted));
        };
        let request_id = restore_result_request_id(&result).map(str::to_owned);
        let revision = restore_result_revision(&result);
        let accepted = self.apply_default_patch_result_for_runtime(result)?;
        if self
            .pending
            .pending_default_load_request
            .as_ref()
            .is_some_and(|(expected_id, expected_revision)| {
                request_id.as_deref() == Some(expected_id.as_str())
                    && revision == *expected_revision
            })
        {
            self.pending.pending_default_load_request = None;
        }
        let messages =
            self.store_result_handoff_messages(had_runtime_error, save_flash_serial, grid_owner)?;
        Ok((messages, Some(accepted), false))
    }
}

impl NativeRunner {
    fn handle_message(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        match message {
            HostMessage::TransportPulseStep {
                pulses,
                request_snapshot,
                ..
            } => self.send_transport_pulse_step(pulses, request_snapshot),
            HostMessage::DeviceInput {
                input,
                request_snapshot,
            } => self.send_device_input(input, request_snapshot),
            HostMessage::PresentedRuntimeErrorInput { input } => {
                self.send_presented_runtime_error_input(input)
            }
            HostMessage::MidiRealtimeStart => self.send_midi_realtime_start(),
            HostMessage::MidiRealtimeContinue => self.send_midi_realtime_continue(),
            HostMessage::MidiRealtimeStop => self.send_midi_realtime_stop(),
            HostMessage::TransportStop => self.send_transport_stop(),
            HostMessage::MidiRealtimeClock { pulses, arrival } => {
                self.send_midi_realtime_clock(pulses, arrival)
            }
            HostMessage::MidiControlChange {
                channel,
                controller,
                value,
                detail,
            } => self.send_midi_control_change(crate::runtime::MidiControlChange {
                channel,
                controller,
                value,
                detail,
            }),
            HostMessage::MidiNote {
                channel,
                note,
                velocity,
            } => self.send_midi_note(crate::runtime::MidiNote {
                channel,
                note,
                velocity,
            }),
            HostMessage::RuntimeResult { result } => {
                let is_default_load =
                    result.operation() == crate::RuntimeOperation::StoreLoadDefault;
                let request_id = restore_result_request_id(&result).map(str::to_owned);
                let revision = restore_result_revision(&result);
                let messages = self.send_runtime_result(result)?;
                if is_default_load
                    && self
                        .pending
                        .pending_default_load_request
                        .as_ref()
                        .is_some_and(|(expected_id, expected_revision)| {
                            request_id.as_deref() == Some(expected_id.as_str())
                                && revision == *expected_revision
                        })
                {
                    self.pending.pending_default_load_request = None;
                }
                Ok(messages)
            }
        }
    }

    fn store_result_handoff_messages(
        &mut self,
        had_runtime_error: bool,
        save_flash_serial: u64,
        grid_owner: (usize, super::play_pages::ActivePlayMode, bool),
    ) -> Result<Vec<RunnerMessage>, String> {
        let mut messages = if self.pending.presentation_deferred {
            if !had_runtime_error && self.display.runtime_error_presentation.is_some() {
                self.require_synchronous_action_presentation();
                self.messages_with_snapshot()?
            } else {
                if self.display.auto_save_flash_serial != save_flash_serial {
                    self.display.transients.mark_presentation_due();
                }
                self.messages_without_presentation()?
            }
        } else {
            self.messages_with_snapshot()?
        };
        if self.pending.presentation_deferred {
            messages.extend(self.flush_deferred_menu_apply_music_first(Instant::now())?);
        } else {
            messages.extend(self.flush_deferred_menu_apply_at(Instant::now())?);
        }
        messages.extend(self.release_taken_tiles_since(grid_owner)?);
        self.append_runtime_config_if_changed(&mut messages);
        Ok(messages)
    }
}

fn restore_result_request_id(result: &RuntimeStoreResult) -> Option<&str> {
    match result {
        RuntimeStoreResult::Identified { request_id, .. } => Some(request_id),
        RuntimeStoreResult::RuntimeFailure { error } => error.request_id.as_deref(),
        _ => None,
    }
}

fn restore_result_revision(result: &RuntimeStoreResult) -> Option<u64> {
    match result {
        RuntimeStoreResult::Identified { revision, .. } => *revision,
        RuntimeStoreResult::RuntimeFailure { error } => error.revision,
        _ => None,
    }
}
