use super::syscalls::{self, configure_strict};
use super::{
    CpuMask, EffectiveScheduling, SchedulingFailure, SchedulingFailureStage,
    PI_JACK_CALLBACK_PRIORITY, PI_JACK_CPU, PI_MIRROR_CALLBACK_PRIORITY, PI_MIRROR_CPU,
};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

const GATE_PENDING: u8 = 0;
const GATE_QUALIFIED: u8 = 1;
const GATE_REFUSED: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CallbackSchedulingStatus {
    Pending,
    Qualified(EffectiveScheduling),
    Failed(SchedulingFailure),
    TimedOut,
}

struct CallbackSchedulingState {
    /// What the callback reads for every block: whether it may play. Set with `status`.
    gate: AtomicU8,
    /// The first answer published stays.
    status: Mutex<CallbackSchedulingStatus>,
    published: Condvar,
}

#[derive(Clone)]
pub(crate) struct CallbackSchedulingHandle {
    state: Arc<CallbackSchedulingState>,
    requested_cpu: usize,
    requested_priority: i32,
}

impl CallbackSchedulingHandle {
    pub(crate) fn new_jack() -> Self {
        Self::new(PI_JACK_CPU, PI_JACK_CALLBACK_PRIORITY)
    }

    pub(crate) fn new_mirror() -> Self {
        Self::new(PI_MIRROR_CPU, PI_MIRROR_CALLBACK_PRIORITY)
    }

    fn new(requested_cpu: usize, requested_priority: i32) -> Self {
        Self {
            state: Arc::new(CallbackSchedulingState {
                gate: AtomicU8::new(GATE_PENDING),
                status: Mutex::new(CallbackSchedulingStatus::Pending),
                published: Condvar::new(),
            }),
            requested_cpu,
            requested_priority,
        }
    }

    /// Whether the callback may play. Its first call promotes its thread; only the stream's one
    /// callback thread calls this.
    pub(crate) fn configure_callback_thread(&self) -> bool {
        match self.state.gate.load(Ordering::Acquire) {
            GATE_PENDING => {
                let status = match configure_strict(self.requested_cpu, self.requested_priority) {
                    Ok(effective) => CallbackSchedulingStatus::Qualified(effective),
                    Err(failure) => CallbackSchedulingStatus::Failed(failure),
                };
                matches!(self.publish(status), CallbackSchedulingStatus::Qualified(_))
            }
            gate => gate == GATE_QUALIFIED,
        }
    }

    /// Publishes `status` unless another answer came first; the answer that stands.
    fn publish(&self, status: CallbackSchedulingStatus) -> CallbackSchedulingStatus {
        let mut published = self.lock_status();
        if *published != CallbackSchedulingStatus::Pending {
            return *published;
        }
        *published = status;
        let gate = match status {
            CallbackSchedulingStatus::Qualified(_) => GATE_QUALIFIED,
            _ => GATE_REFUSED,
        };
        self.state.gate.store(gate, Ordering::Release);
        drop(published);
        self.state.published.notify_all();
        status
    }

    fn lock_status(&self) -> std::sync::MutexGuard<'_, CallbackSchedulingStatus> {
        self.state
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    pub(crate) fn status(&self) -> CallbackSchedulingStatus {
        *self.lock_status()
    }

    // Blocks instead of yielding: the callback thread may share this CPU at a lower priority
    // until it promotes itself.
    pub(crate) fn wait_for_status(&self, timeout: Duration) -> CallbackSchedulingStatus {
        *self
            .state
            .published
            .wait_timeout_while(self.lock_status(), timeout, |status| {
                *status == CallbackSchedulingStatus::Pending
            })
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }

    #[cfg(test)]
    pub(crate) fn requested_priority(&self) -> i32 {
        self.requested_priority
    }

    #[cfg(test)]
    pub(crate) fn requested_cpu(&self) -> usize {
        self.requested_cpu
    }

    fn timeout_failure(&self) -> SchedulingFailure {
        SchedulingFailure {
            stage: SchedulingFailureStage::Timeout,
            errno: 0,
            requested_cpu: self.requested_cpu,
            requested_priority: self.requested_priority,
            observed_mask: CpuMask::empty(),
            observed_policy: 0,
            observed_priority: 0,
        }
    }
}

pub(crate) fn qualify_callback_scheduler(
    sink_label: &str,
    scheduler: &CallbackSchedulingHandle,
    timeout: Duration,
) -> Result<EffectiveScheduling, String> {
    let mut status = scheduler.wait_for_status(timeout);
    if status == CallbackSchedulingStatus::Pending {
        status = scheduler.publish(CallbackSchedulingStatus::TimedOut);
    }
    match status {
        CallbackSchedulingStatus::Qualified(effective) => {
            eprintln!(
                "{sink_label} audio callback scheduling qualified: cpu={} policy=SCHED_FIFO priority={}",
                effective.cpu.unwrap_or(usize::MAX),
                effective.priority,
            );
            Ok(effective)
        }
        CallbackSchedulingStatus::Failed(failure) => {
            Err(syscalls::format_failure(sink_label, failure))
        }
        CallbackSchedulingStatus::TimedOut | CallbackSchedulingStatus::Pending => Err(
            syscalls::format_failure(sink_label, scheduler.timeout_failure()),
        ),
    }
}
