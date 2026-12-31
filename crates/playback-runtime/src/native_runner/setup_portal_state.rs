use crate::protocol::{
    RunnerMessage, RuntimePlatformEffect, RuntimeSetupPortalDisposition,
    RuntimeSetupPortalErrorCode, RuntimeSetupPortalPhase, RuntimeSetupPortalStatus,
};

use super::{DeviceInput, NativeRunner, NativeSetupPortalState};

impl NativeRunner {
    pub(super) fn apply_setup_portal_status(
        &mut self,
        status: RuntimeSetupPortalStatus,
        request_id: Option<String>,
        revision: Option<u64>,
    ) {
        let prior_visibility = self.display.setup_portal.as_ref().map(|current| {
            (
                current.visible,
                (current.request_id.is_none() || current.request_id == request_id)
                    && request_id.is_some(),
                current.status.phase == status.phase
                    || (!current.visible && stops_hotspot(&current.status.phase)),
            )
        });
        if let Some(current) = self.display.setup_portal.as_ref() {
            if current.request_id.is_some() && request_id.is_none() {
                return;
            }
            if matches!((current.revision, revision), (Some(old), Some(new)) if new < old) {
                return;
            }
            if current.request_id.is_some()
                && request_id.is_some()
                && current.request_id != request_id
            {
                match (current.revision, revision) {
                    (Some(old), Some(new)) if new <= old => return,
                    (Some(_), None) => return,
                    _ => {}
                }
            }
            if current.request_id == request_id
                && (status.phase.rank() < current.status.phase.rank()
                    || (current.status.phase.is_terminal()
                        && status.phase.is_terminal()
                        && current.status.phase != status.phase))
            {
                return;
            }
        }
        let phase_changed = self
            .display
            .setup_portal
            .as_ref()
            .is_none_or(|current| current.status.phase != status.phase);
        let newly_succeeded = phase_changed && status.phase == RuntimeSetupPortalPhase::Succeeded;
        let visible = if matches!(
            status.phase,
            RuntimeSetupPortalPhase::Succeeded
                | RuntimeSetupPortalPhase::Stopped
                | RuntimeSetupPortalPhase::TimedOut
        ) {
            false
        } else if status.error_code == Some(RuntimeSetupPortalErrorCode::RadioRestartRequired) {
            true
        } else {
            prior_visibility
                .filter(|(_, same_request, keeps_visibility)| *same_request && *keeps_visibility)
                .map(|(visible, _, _)| visible)
                .unwrap_or(true)
        };
        self.display.setup_portal = Some(NativeSetupPortalState {
            status,
            request_id,
            revision,
            visible,
        });
        if phase_changed {
            self.record_display_interaction();
        }
        if newly_succeeded {
            self.show_system_info_after_setup();
        }
    }

    fn show_system_info_after_setup(&mut self) {
        self.open_system_info();
        self.outbox
            .push_platform_effect(RuntimePlatformEffect::SystemInfoRequest);
    }

    pub(super) fn stop_for_setup_portal(&mut self) {
        self.stop_cutting_every_sound();
        self.display.setup_portal = Some(NativeSetupPortalState {
            status: RuntimeSetupPortalStatus {
                phase: RuntimeSetupPortalPhase::Starting,
                disposition: Some(RuntimeSetupPortalDisposition::Accepted),
                portal_suffix: None,
                portal_passphrase: None,
                reboot_required: false,
                error_code: None,
            },
            request_id: None,
            revision: None,
            visible: true,
        });
    }

    pub(super) fn handle_setup_portal_modal_input(
        &mut self,
        input: DeviceInput,
    ) -> Result<Vec<RunnerMessage>, String> {
        let close_requested = matches!(
            input,
            DeviceInput::EncoderPress { ref id } if id.as_deref().unwrap_or("main") == "main"
        ) || matches!(input, DeviceInput::ButtonA { pressed } if pressed.unwrap_or(true));
        if close_requested {
            if let Some(setup) = self.display.setup_portal.as_mut() {
                setup.visible = false;
                if stops_hotspot(&setup.status.phase) {
                    return self
                        .messages_with_effects(vec![RuntimePlatformEffect::SetupPortalClose]);
                }
            }
        }
        self.messages_with_snapshot()
    }

    pub(super) fn setup_portal_closing(&self) -> bool {
        self.display
            .setup_portal
            .as_ref()
            .is_some_and(|setup| !setup.visible && !setup.status.phase.is_terminal())
    }
}

fn stops_hotspot(phase: &RuntimeSetupPortalPhase) -> bool {
    matches!(
        phase,
        RuntimeSetupPortalPhase::Starting | RuntimeSetupPortalPhase::PortalReady
    )
}
