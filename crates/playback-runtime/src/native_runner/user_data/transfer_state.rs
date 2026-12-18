use crate::protocol::{RunnerMessage, RuntimeUserDataTransferPhase, RuntimeUserDataTransferStatus};

use super::super::{DeviceInput, NativeRunner, NativeUserDataTransferState};

impl NativeRunner {
    pub(in crate::native_runner) fn apply_user_data_transfer_status(
        &mut self,
        status: RuntimeUserDataTransferStatus,
        request_id: Option<String>,
        revision: Option<u64>,
    ) {
        if let Some(current) = self.display.user_data_transfer.as_ref() {
            if matches!((current.revision, revision), (Some(old), Some(new)) if new < old) {
                return;
            }
            if current.request_id.is_some()
                && request_id.is_some()
                && current.request_id != request_id
                && matches!((current.revision, revision), (Some(old), Some(new)) if new <= old)
            {
                return;
            }
        }
        if status.phase == RuntimeUserDataTransferPhase::Closed {
            self.display.user_data_transfer = None;
            return;
        }
        let was_confirming = self
            .display
            .user_data_transfer
            .as_ref()
            .is_some_and(|current| current.status.phase.is_confirmation());
        if was_confirming || status.phase.is_confirmation() {
            // The board takes Main or Back as the answer without the runner seeing it, so the
            // question and whatever follows it must be lit.
            self.record_display_interaction();
        }
        self.display.user_data_transfer = Some(NativeUserDataTransferState {
            status,
            request_id,
            revision,
            visible: true,
        });
    }

    /// The transfer question on the last scene the display drew: the one a Main or Back press
    /// answers, even when a newer question already replaced it in the runner.
    pub fn drawn_transfer_question(&self) -> Option<RuntimeUserDataTransferPhase> {
        self.display.drawn_transfer_question.clone()
    }

    /// The board takes Main and Back while an uploaded backup or an export request waits, so this
    /// question outranks every other screen and input route except a restore that is already
    /// running.
    pub(in crate::native_runner) fn transfer_confirmation(
        &self,
    ) -> Option<&NativeUserDataTransferState> {
        self.display.user_data_transfer.as_ref().filter(|transfer| {
            transfer.status.phase.is_confirmation() && !self.user_data_restore_is_active()
        })
    }

    pub(in crate::native_runner) fn handle_user_data_transfer_modal_input(
        &mut self,
        input: DeviceInput,
    ) -> Result<Vec<RunnerMessage>, String> {
        let main_pressed = matches!(
            input,
            DeviceInput::EncoderPress { ref id } if id.as_deref().unwrap_or("main") == "main"
        );
        let back_pressed =
            matches!(input, DeviceInput::ButtonA { pressed } if pressed.unwrap_or(true));
        if self.transfer_confirmation().is_some() {
            return self.messages_with_snapshot();
        }
        if main_pressed {
            let should_close = self
                .display
                .user_data_transfer
                .as_ref()
                .is_some_and(|state| state.status.phase == RuntimeUserDataTransferPhase::Ready);
            self.display.user_data_transfer = None;
            if should_close {
                return self.messages_with_effects(vec![
                    super::super::RuntimePlatformEffect::UserDataTransferClose,
                ]);
            }
        } else if back_pressed {
            let Some(state) = self.display.user_data_transfer.as_mut() else {
                return self.messages_with_snapshot();
            };
            if state.status.phase == RuntimeUserDataTransferPhase::Ready {
                state.visible = false;
            } else {
                self.display.user_data_transfer = None;
            }
        }
        self.messages_with_snapshot()
    }
}
