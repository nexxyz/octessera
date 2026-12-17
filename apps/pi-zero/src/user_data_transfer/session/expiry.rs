//! How a session ends: its deadline, what may outlive it, a staged restore timing out, and
//! revoking the code.

use super::super::*;
use super::{queue_transfer_status, transfer_closed_status};

/// The longest one backup or upload may run: a full bundle with media at about 2.5 MB/s.
pub(in crate::user_data_transfer) const MAX_TRANSFER_TIME: Duration =
    Duration::from_secs(2 * 60 * 60);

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
                        status: "timed_out",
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

    fn revoke(&self) {
        let pending = revoke_inner(&self.inner);
        if let Some(pending) = pending {
            super::remove_stage(&pending.staged);
        }
    }
}

pub(in crate::user_data_transfer) fn deadline_passed(state: &TransferState, now: Instant) -> bool {
    state.expires_at.is_some_and(|deadline| now >= deadline)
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

pub(in crate::user_data_transfer) fn revoke_inner(inner: &TransferInner) -> Option<PendingRestore> {
    inner.stop.store(true, Ordering::Release);
    let Ok(mut state) = inner.state.lock() else {
        return None;
    };
    let was_active = state.active;
    state.active = false;
    state.code = None;
    state.endpoint = None;
    state.network = None;
    state.expires_at = None;
    state.auth_failures = 0;
    if was_active {
        queue_runtime_status(
            &mut state,
            RuntimeStoreResult::UserDataTransferStatus {
                status: transfer_closed_status(),
            },
        );
    }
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
