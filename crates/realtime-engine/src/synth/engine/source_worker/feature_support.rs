use super::{SourceWorkerRuntime, SOURCE_WORKER_COUNT};
#[cfg(test)]
use crossbeam_channel::bounded;
use std::sync::atomic::Ordering;
use std::time::Duration;

impl SourceWorkerRuntime {
    pub fn set_pause_for_parity_for_test(&self, parity: usize, paused: bool) {
        self.test_controls[parity]
            .pause
            .store(paused, Ordering::Release);
    }

    pub fn wait_until_paused_for_test(&self, parity: usize, timeout: Duration) -> bool {
        let entered = &self.test_controls[parity].pause_entered;
        let deadline = std::time::Instant::now() + timeout;
        while !entered.load(Ordering::Acquire) {
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::yield_now();
        }
        true
    }

    pub fn jobs_started_for_test(&self) -> [u64; SOURCE_WORKER_COUNT] {
        self.test_controls
            .each_ref()
            .map(|controls| controls.jobs_started.load(Ordering::Relaxed))
    }

    pub fn set_deadline_for_test(&mut self, deadline: Duration) {
        self.deadline_override = Some(deadline);
    }

    pub fn routing_tree_deadline_for_test(&self, frames: usize) -> Duration {
        self.routing_tree_deadline_duration(frames)
    }

    pub fn routing_absolute_deadline_for_test(&self) -> Option<std::time::Instant> {
        self.routing_absolute_deadline
    }

    pub fn completion_states_for_test(&self) -> [bool; SOURCE_WORKER_COUNT] {
        self.done_rxs.each_ref().map(|done_rx| !done_rx.is_empty())
    }

    #[cfg(test)]
    pub fn disconnect_completion_for_test(&mut self, parity: usize) {
        let (sender, receiver) = bounded(0);
        drop(sender);
        self.done_rxs[parity] = receiver;
    }
}
