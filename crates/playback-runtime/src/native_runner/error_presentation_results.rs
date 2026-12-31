use crate::protocol::{
    is_midi_input_list_failure, RunnerMessage, RuntimeStoreResult, MIDI_INPUTS_ERROR_LINE,
    MIDI_INPUTS_ERROR_TITLE,
};

use super::{DeviceInput, NativeRunner, NativeRuntimeErrorPresentation};

impl NativeRunner {
    pub(super) fn handle_runtime_error_presentation_input(
        &mut self,
        input: DeviceInput,
        emit_dismissal: bool,
    ) -> Result<Vec<RunnerMessage>, String> {
        let dismiss_requested = matches!(
            &input,
            DeviceInput::EncoderPress { id }
                if id.as_deref().unwrap_or("main") == "main"
        ) || matches!(&input, DeviceInput::ButtonA { pressed } if pressed.unwrap_or(true));
        if dismiss_requested {
            self.display.runtime_error_presentation = None;
        }
        let mut messages = Vec::with_capacity(3);
        if dismiss_requested && emit_dismissal {
            messages.push(RunnerMessage::PresentedRuntimeErrorDismissed);
        }
        messages.push(RunnerMessage::Snapshot {
            snapshot: self.snapshot()?,
        });
        messages.push(RunnerMessage::RuntimeStatus {
            status: self.status(),
        });
        Ok(messages)
    }

    pub(super) fn apply_error_presentation_result(
        &mut self,
        result: RuntimeStoreResult,
    ) -> Result<(), String> {
        match result {
            RuntimeStoreResult::DeviceConfigStatus { message, .. }
            | RuntimeStoreResult::UsbSdTransferStatus { message, .. }
            | RuntimeStoreResult::UserDataExportStatus { message } => {
                self.show_toast(message);
            }
            RuntimeStoreResult::DeviceUpdateStatus { message, .. } => {
                self.show_toast(message);
            }
            RuntimeStoreResult::RecordingStatus {
                message, active, ..
            } => {
                let now = self.display.transients.now();
                self.display.transients.set_recording(active, now);
                self.show_toast(message);
            }
            RuntimeStoreResult::RuntimeFailure { error }
                if error.operation == crate::RuntimeOperation::SystemInfo =>
            {
                self.display.runtime_error_presentation = None;
                if let Some(modal) = self.display.system_info_modal.as_mut() {
                    Self::set_system_info_error(
                        modal,
                        super::RuntimeSystemInfoError {
                            code: error.code,
                            message: error
                                .message
                                .unwrap_or_else(|| "system info request failed".into()),
                        },
                    );
                    modal.scroll = 0;
                }
            }
            RuntimeStoreResult::RuntimeFailure { error } => {
                if error.operation.is_retried_save() {
                    if self.display.shown_save_failures.contains(&error.operation) {
                        return Ok(());
                    }
                    self.display
                        .shown_save_failures
                        .push(error.operation.clone());
                }
                self.display.runtime_error_presentation = None;
                if error.operation == crate::RuntimeOperation::Recording {
                    let now = self.display.transients.now();
                    self.display.transients.set_recording_start_pending(false);
                    // A failed request (a Stop the host refused) leaves the take running.
                    if error.request_id.is_none() {
                        self.display.transients.set_recording(false, now);
                    }
                }
                let changed_instruments = self.mark_sample_unavailable_from_error(&error);
                if is_midi_input_list_failure(&error.domain, &error.code, &error.operation) {
                    self.display.runtime_error_presentation =
                        Some(NativeRuntimeErrorPresentation {
                            title: MIDI_INPUTS_ERROR_TITLE.into(),
                            lines: vec![MIDI_INPUTS_ERROR_LINE.into()],
                        });
                    self.show_toast(MIDI_INPUTS_ERROR_LINE);
                } else {
                    if error.operation == crate::RuntimeOperation::SetupPortal {
                        self.display.setup_portal = None;
                    }
                    self.end_refused_usb_sd_transfer(&error);
                    self.display.runtime_error_presentation =
                        Some(runtime_error_presentation(&error));
                }
                self.show_instruments_rows(&changed_instruments);
            }
            _ => {}
        }
        Ok(())
    }
}

impl NativeRunner {
    /// The host silenced the internal audio for the transfer start `request_id` answers, which
    /// ended a sample preview requested before it with the rest of the sound.
    pub(super) fn end_answered_usb_sd_transfer_start(&mut self, request_id: &str) {
        if self.forget_usb_sd_transfer_start(request_id) {
            self.display.transients.end_sample_preview();
        }
    }

    fn forget_usb_sd_transfer_start(&mut self, request_id: &str) -> bool {
        let starts = &mut self.display.usb_sd_transfer_starts;
        let waiting = starts.len();
        starts.retain(|start| start != request_id);
        starts.len() != waiting
    }

    /// Closes the transfer screen when `error` answers its start. A host refuses a start before
    /// it silences anything, as unavailable or unsupported; any other failure came after the
    /// silence, which ended a sample preview with the rest of the sound.
    fn end_refused_usb_sd_transfer(&mut self, error: &crate::RuntimeErrorFacts) {
        let Some(request_id) = error.request_id.as_deref() else {
            return;
        };
        let answers_screen = self
            .display
            .usb_sd_transfer_modal
            .as_ref()
            .is_some_and(|modal| modal.start_request.as_deref() == Some(request_id));
        if answers_screen {
            self.display.usb_sd_transfer_modal = None;
        }
        let silenced = !matches!(
            error.code,
            crate::RuntimeErrorCode::Unavailable | crate::RuntimeErrorCode::Unsupported
        );
        if self.forget_usb_sd_transfer_start(request_id) && silenced {
            self.display.transients.end_sample_preview();
        }
    }

    /// A save that works again lets its next failure reach the screen.
    pub(super) fn forget_shown_save_failure_after_success(&mut self, result: &RuntimeStoreResult) {
        let result = match result {
            RuntimeStoreResult::Identified { result, .. } => result.as_ref(),
            result => result,
        };
        let succeeded = matches!(
            result,
            RuntimeStoreResult::SaveDefaultResult { ok: true, .. }
                | RuntimeStoreResult::SaveBackupResult { ok: true }
                | RuntimeStoreResult::SaveRecoveryResult { ok: true }
                | RuntimeStoreResult::SaveSystemResult { ok: true }
        );
        if succeeded {
            self.forget_shown_save_failure(&result.operation());
        }
    }

    pub(super) fn forget_shown_save_failure(&mut self, operation: &crate::RuntimeOperation) {
        let shown = self.display.shown_save_failures.len();
        self.display
            .shown_save_failures
            .retain(|shown| shown != operation);
        if self.display.shown_save_failures.len() != shown {
            self.display.transients.mark_presentation_due();
        }
    }
}

pub(super) fn runtime_error_presentation(
    error: &crate::protocol::RuntimeErrorFacts,
) -> NativeRuntimeErrorPresentation {
    let metadata = crate::oled_frame::OledRuntimeErrorMetadata {
        domain: Some(error.domain.clone()),
        code: Some(error.code.clone()),
        operation: Some(error.operation.clone()),
        message: error.message.clone(),
        preset_name: error.preset_name.clone(),
    };
    let screen = crate::oled_frame::runtime_error_screen(&metadata);
    NativeRuntimeErrorPresentation {
        title: screen.title.into(),
        lines: crate::oled_frame::runtime_error_rows(
            &screen.text,
            metadata.operation_id().as_deref(),
        )
        .into_iter()
        .collect(),
    }
}
