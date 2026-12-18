//! How a session ends: its deadline, what may outlive it, a staged restore timing out, and
//! revoking the code.

use super::super::*;
use super::{queue_transfer_status, transfer_closed_status};

/// The longest one backup or upload may run: a full bundle with media at about 2.5 MB/s.
const MAX_TRANSFER_TIME: Duration = Duration::from_secs(2 * 60 * 60);

impl UserDataTransferService {
    pub(crate) fn expire_if_needed(&self) {
        let Ok(_open_guard) = self.inner.open_lock.lock() else {
            return;
        };
        self.expire_if_needed_locked();
    }

    pub(super) fn expire_if_needed_locked(&self) {
        let now = Instant::now();
        let pending = self.inner.state.lock().ok().and_then(|mut state| {
            if !matches!(&state.restore, RestoreState::Pending(pending) if now >= pending.expires_at) {
                return None;
            }
            match std::mem::replace(&mut state.restore, RestoreState::None) {
                RestoreState::Pending(pending) => {
                    state.restore = RestoreState::Finished {
                        session: pending.session.clone(),
                        outcome: RestoreOutcome::TimedOut,
                    };
                    queue_transfer_status(&mut state);
                    Some(*pending)
                }
                other => {
                    state.restore = other;
                    None
                }
            }
        });
        if let Some(pending) = pending {
            super::remove_stage(&pending.staged);
        }
        let portal_expired = self
            .inner
            .state
            .lock()
            .is_ok_and(|state| deadline_passed(&state, now) && !outlives_deadline(&state, now));
        if portal_expired {
            self.revoke();
        }
    }

    pub(super) fn revoke(&self) {
        let pending = revoke_inner(&self.inner);
        if let Some(pending) = pending {
            super::remove_stage(&pending.staged);
        }
    }
}

pub(in crate::user_data_transfer) fn deadline_passed(state: &TransferState, now: Instant) -> bool {
    state
        .session
        .as_ref()
        .is_some_and(|session| now >= session.expires_at)
}

/// Past its deadline a session takes no new request but stays open for the backup or upload
/// still running, up to `MAX_TRANSFER_TIME` from its start, and for an uploaded restore waiting
/// for its confirmation or running.
pub(super) fn outlives_deadline(state: &TransferState, now: Instant) -> bool {
    state
        .request_in_flight
        .is_some_and(|started| now < started + MAX_TRANSFER_TIME)
        || matches!(&state.restore, RestoreState::Pending(pending) if now < pending.expires_at)
        || matches!(state.restore, RestoreState::Restoring { .. })
}

/// Revokes the session and tells the device card it closed.
pub(in crate::user_data_transfer) fn revoke_inner(inner: &TransferInner) -> Option<PendingRestore> {
    inner.stop.store(true, Ordering::Release);
    let Ok(mut state) = inner.state.lock() else {
        return None;
    };
    revoke_locked(inner, &mut state)
}

pub(super) fn revoke_locked(
    inner: &TransferInner,
    state: &mut TransferState,
) -> Option<PendingRestore> {
    inner.stop.store(true, Ordering::Release);
    let was_active = state.session.is_some();
    let pending = end_session_state(state);
    if was_active {
        queue_runtime_status(
            state,
            RuntimeStoreResult::UserDataTransferStatus {
                status: transfer_closed_status(),
            },
        );
    }
    pending
}

/// The one session reset: no code, address or deadline. A staged restore comes back for its
/// stage to be removed; a running restore stays.
pub(super) fn end_session_state(state: &mut TransferState) -> Option<PendingRestore> {
    state.session = None;
    match std::mem::replace(&mut state.restore, RestoreState::None) {
        RestoreState::Pending(pending) => Some(*pending),
        RestoreState::Restoring { session } => {
            state.restore = RestoreState::Restoring { session };
            None
        }
        other => {
            state.restore = other;
            None
        }
    }
}
