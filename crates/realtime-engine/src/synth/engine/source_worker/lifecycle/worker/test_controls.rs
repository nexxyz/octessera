use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;

#[derive(Default)]
pub(in super::super::super) struct WorkerTestControls {
    pub(in super::super::super) jobs_started: AtomicU64,
    pub(in super::super::super) pause: AtomicBool,
    pub(in super::super::super) pause_entered: AtomicBool,
    panic_on_job: AtomicBool,
    #[cfg(test)]
    pub(in super::super::super) render_delay_ms: AtomicU64,
    #[cfg(test)]
    pub(in super::super) reverse_completion: Arc<ReverseCompletion>,
}

impl WorkerTestControls {
    pub(in super::super) fn for_both_workers() -> [Arc<Self>; 2] {
        let first = Self::default();
        let second = Self {
            #[cfg(test)]
            reverse_completion: Arc::clone(&first.reverse_completion),
            ..Self::default()
        };
        [Arc::new(first), Arc::new(second)]
    }

    pub(in super::super) fn panic_on_next_job(&self) {
        self.panic_on_job.store(true, Ordering::Release);
    }

    /// Makes each render take at least `render_delay_ms`.
    #[cfg(test)]
    pub(super) fn delay_render(&self) {
        let delay = std::time::Duration::from_millis(self.render_delay_ms.load(Ordering::Acquire));
        if !delay.is_zero() {
            std::thread::sleep(delay);
        }
    }

    /// Counts the job, holds it while paused and tells whether it has to panic.
    pub(super) fn start_job(&self) -> bool {
        self.jobs_started.fetch_add(1, Ordering::Relaxed);
        self.pause_entered.store(true, Ordering::Release);
        while self.pause.load(Ordering::Acquire) {
            std::hint::spin_loop();
        }
        self.pause_entered.store(false, Ordering::Release);
        self.panic_on_job.swap(false, Ordering::AcqRel)
    }
}

/// Makes worker 0 wait with its completion until worker 1 has sent its own.
#[cfg(test)]
#[derive(Default)]
pub(in super::super) struct ReverseCompletion {
    enabled: AtomicBool,
    parity_one_done: AtomicBool,
    order: Mutex<Vec<usize>>,
}

#[cfg(test)]
impl ReverseCompletion {
    pub(in super::super) fn set(&self, enabled: bool) {
        self.parity_one_done.store(false, Ordering::Release);
        self.take_order();
        self.enabled.store(enabled, Ordering::Release);
    }

    pub(in super::super) fn take_order(&self) -> Vec<usize> {
        std::mem::take(&mut *self.order.lock().expect("reverse completion order lock"))
    }

    pub(super) fn wait_for_turn(&self, parity: usize) {
        while parity == 0
            && self.enabled.load(Ordering::Acquire)
            && !self.parity_one_done.load(Ordering::Acquire)
        {
            std::hint::spin_loop();
        }
    }

    pub(super) fn observe_send(&self, parity: usize) {
        if self.enabled.load(Ordering::Acquire) {
            self.order
                .lock()
                .expect("reverse completion order lock")
                .push(parity);
            self.parity_one_done.store(parity == 1, Ordering::Release);
        }
    }
}
