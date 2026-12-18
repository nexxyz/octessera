//! What the session tells the runtime: the device card's status, queued until the runtime takes
//! it, answered with the request that opened the session.

use super::super::*;
use super::TRANSFER_LIFETIME;

impl UserDataTransferService {
    pub(crate) fn take_runtime_status(&self) -> Option<HostMessage> {
        let queued = {
            let mut state = self.inner.state.lock().ok()?;
            state.runtime_statuses.pop_front()?
        };
        Some(HostMessage::RuntimeResult {
            result: queued
                .result
                .with_identity(queued.identity.request_id, queued.identity.revision),
        })
    }
}

impl From<&RuntimePlatformRequest> for TransferIdentity {
    fn from(request: &RuntimePlatformRequest) -> Self {
        Self {
            request_id: request.request_id.clone(),
            revision: request.revision,
        }
    }
}

pub(super) fn identified_transfer_status(
    status: RuntimeUserDataTransferStatus,
    request: &RuntimePlatformRequest,
) -> HostMessage {
    HostMessage::RuntimeResult {
        result: RuntimeStoreResult::UserDataTransferStatus { status }
            .with_identity(request.request_id.clone(), request.revision),
    }
}

pub(super) fn transfer_closed_status() -> RuntimeUserDataTransferStatus {
    RuntimeUserDataTransferStatus {
        phase: RuntimeUserDataTransferPhase::Closed,
        url: None,
        code: None,
        expires_in_seconds: None,
    }
}

pub(super) fn transfer_status_for_state(
    state: &TransferState,
    now: Instant,
) -> Option<RuntimeUserDataTransferStatus> {
    let OpenSession {
        code,
        endpoint,
        network,
        expires_at,
        ..
    } = state.session.as_ref()?;
    let (endpoint, network, expires_at) = (*endpoint, *network, *expires_at);
    let remaining = expires_at.saturating_duration_since(now);
    let expires_in_seconds = remaining
        .as_secs()
        .saturating_add(u64::from(remaining.subsec_nanos() > 0))
        .clamp(1, TRANSFER_LIFETIME.as_secs()) as u16;
    let phase = if matches!(state.restore, RestoreState::Pending(_)) {
        RuntimeUserDataTransferPhase::ConfirmRestore
    } else if matches!(state.export, ExportGate::Asking { answer: None, .. }) {
        RuntimeUserDataTransferPhase::ConfirmExport
    } else if state
        .session
        .as_ref()
        .is_some_and(|session| session.stop_asked)
    {
        RuntimeUserDataTransferPhase::ConfirmStop
    } else {
        RuntimeUserDataTransferPhase::Ready
    };
    Some(RuntimeUserDataTransferStatus {
        phase,
        url: Some(format!("http://{}:{}", network.address, endpoint.port())),
        code: Some(code.clone()),
        expires_in_seconds: Some(expires_in_seconds),
    })
}

pub(in crate::user_data_transfer) fn queue_runtime_status(
    state: &mut TransferState,
    result: RuntimeStoreResult,
) {
    let Some(identity) = state.request_identity.clone() else {
        return;
    };
    state
        .runtime_statuses
        .push_back(QueuedRuntimeStatus { result, identity });
}

/// Tells the device card that a restore started or stopped waiting for its confirmation.
pub(in crate::user_data_transfer) fn queue_transfer_status(state: &mut TransferState) {
    if let Some(status) = transfer_status_for_state(state, Instant::now()) {
        queue_runtime_status(state, RuntimeStoreResult::UserDataTransferStatus { status });
    }
}
