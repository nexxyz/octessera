use super::super::source_worker_health::{SourceWorkerHealth, SourceWorkerHealthState};
use super::lifecycle::OwnerEnvelope;
use crossbeam_channel::Sender;
use std::sync::Arc;

/// An owner out of its home mailbox. One that is dropped instead of returned home goes to fault
/// escrow, so the audio thread never frees it, and ends the workers' health.
pub(super) struct OwnerLease {
    pub(super) owner: Option<OwnerEnvelope>,
    pub(super) home_tx: Sender<OwnerEnvelope>,
    pub(super) fault_tx: Sender<OwnerEnvelope>,
    pub(super) health: Arc<SourceWorkerHealthState>,
}

impl OwnerLease {
    pub(super) fn return_home(mut self) {
        if let Some(owner) = self.owner.take() {
            self.owner = self
                .home_tx
                .try_send(owner)
                .err()
                .map(|error| error.into_inner());
        }
    }
}

impl Drop for OwnerLease {
    fn drop(&mut self) {
        let Some(owner) = self.owner.take() else {
            return;
        };
        self.health.latch(SourceWorkerHealth::CompletionFailed);
        if let Err(error) = self.fault_tx.try_send(owner) {
            self.owner = Some(error.into_inner());
        }
    }
}
