use super::super::source_worker_health::SourceWorkerHealth;
use super::lease::OwnerLease;
use super::{CompletedEnvelope, OwnerEnvelope, SourceWorkerRuntime, SOURCE_WORKER_COUNT};
use crossbeam_channel::TryRecvError;
use std::sync::Arc;
use std::time::Instant;

impl SourceWorkerRuntime {
    /// Waits until both workers have answered or `deadline` passes, which is a miss.
    pub(super) fn collect_wave(&mut self, deadline: Instant) -> Option<()> {
        while self.in_flight_mask != 0 {
            self.accept_available_completions();
            if self.in_flight_mask != 0 && Instant::now() >= deadline {
                if self.health.status() == SourceWorkerHealth::Healthy {
                    self.health.latch(SourceWorkerHealth::DeadlineMiss);
                }
                return None;
            }
        }
        (self.health.status() == SourceWorkerHealth::Healthy).then_some(())
    }

    pub(super) fn accept_available_completions(&mut self) {
        for parity in 0..SOURCE_WORKER_COUNT {
            let worker_mask = 1 << parity;
            if self.in_flight_mask & worker_mask == 0 {
                continue;
            }
            match self.done_rxs[parity].try_recv() {
                Ok(completion) => self.accept_completion(parity, completion),
                Err(TryRecvError::Empty) => continue,
                Err(TryRecvError::Disconnected) => self.latch_completion_failure(),
            }
            self.in_flight_mask &= !worker_mask;
        }
    }

    fn accept_completion(&mut self, parity: usize, completion: CompletedEnvelope) {
        let lease = self.lease(parity, completion.owner);
        if !completion.render_ok {
            self.health.latch(SourceWorkerHealth::WorkerExited);
        } else if self.expected_stamp == Some(completion.stamp) {
            self.quantum_busy_ns[parity] = completion.dsp_duration_ns;
            lease.return_home();
        }
    }

    pub(super) fn lease_homes(&self) -> Option<[OwnerLease; SOURCE_WORKER_COUNT]> {
        let first = self.home_rxs[0].try_recv().ok()?;
        let first = self.lease(0, first);
        let second = self.home_rxs[1].try_recv().ok()?;
        Some([first, self.lease(1, second)])
    }

    fn lease(&self, parity: usize, owner: OwnerEnvelope) -> OwnerLease {
        OwnerLease {
            owner: Some(owner),
            home_tx: self.home_txs[parity].clone(),
            fault_tx: self.fault_txs[parity].clone(),
            health: Arc::clone(&self.health),
        }
    }
}
