#[cfg(feature = "routing-tree-executor")]
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SourceWorkerHealth {
    Disabled = 0,
    Healthy = 1,
    DeadlineMiss = 2,
    DispatchFailed = 3,
    CompletionFailed = 4,
    WorkerExited = 5,
    InvalidBlock = 6,
}

impl SourceWorkerHealth {
    pub const fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Disabled,
            1 => Self::Healthy,
            2 => Self::DeadlineMiss,
            3 => Self::DispatchFailed,
            4 => Self::CompletionFailed,
            5 => Self::WorkerExited,
            6 => Self::InvalidBlock,
            _ => Self::CompletionFailed,
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::DispatchFailed | Self::CompletionFailed | Self::WorkerExited | Self::InvalidBlock
        )
    }

    pub const fn is_recovering(self) -> bool {
        matches!(self, Self::DeadlineMiss)
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Healthy => "healthy",
            Self::DeadlineMiss => "deadline_miss",
            Self::DispatchFailed => "dispatch_failed",
            Self::CompletionFailed => "completion_failed",
            Self::WorkerExited => "worker_exited",
            Self::InvalidBlock => "invalid_block",
        }
    }
}

#[cfg(feature = "routing-tree-executor")]
pub(super) struct SourceWorkerHealthState(AtomicU8);

#[cfg(feature = "routing-tree-executor")]
impl SourceWorkerHealthState {
    pub(super) fn new(status: SourceWorkerHealth) -> Self {
        Self(AtomicU8::new(status as u8))
    }

    pub(super) fn status(&self) -> SourceWorkerHealth {
        SourceWorkerHealth::from_u8(self.0.load(Ordering::Acquire))
    }

    /// Keeps the first failure: only a missed deadline can still turn into a terminal one.
    pub(super) fn latch(&self, health: SourceWorkerHealth) {
        let _ = self
            .0
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
                let current = SourceWorkerHealth::from_u8(current);
                (current == SourceWorkerHealth::Healthy
                    || (current.is_recovering() && health.is_terminal()))
                .then_some(health as u8)
            });
    }

    pub(super) fn recover(&self) -> bool {
        self.0
            .compare_exchange(
                SourceWorkerHealth::DeadlineMiss as u8,
                SourceWorkerHealth::Healthy as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }
}

#[cfg(all(test, feature = "routing-tree-executor"))]
mod tests {
    use super::*;

    #[test]
    fn deadline_miss_recovers_and_fatal_status_is_immutable() {
        let health = SourceWorkerHealthState::new(SourceWorkerHealth::Healthy);
        health.latch(SourceWorkerHealth::DeadlineMiss);
        health.latch(SourceWorkerHealth::DeadlineMiss);
        assert_eq!(health.status(), SourceWorkerHealth::DeadlineMiss);

        assert!(health.recover());
        assert_eq!(health.status(), SourceWorkerHealth::Healthy);
        assert!(!health.recover());

        health.latch(SourceWorkerHealth::DeadlineMiss);
        health.latch(SourceWorkerHealth::CompletionFailed);
        health.latch(SourceWorkerHealth::DeadlineMiss);
        health.latch(SourceWorkerHealth::WorkerExited);
        assert_eq!(health.status(), SourceWorkerHealth::CompletionFailed);
        assert!(!health.recover());
    }
}
