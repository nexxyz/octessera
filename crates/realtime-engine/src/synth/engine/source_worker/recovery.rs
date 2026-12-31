use super::super::source_worker_health::SourceWorkerHealth;
use super::super::source_worker_protocol::SourceWorkerRenderDisposition;
use super::super::SynthEngine;
use super::{SourceWorkerRuntime, SOURCE_WORKER_COUNT};
use crossbeam_channel::TryRecvError;

impl SourceWorkerRuntime {
    pub fn refresh_recovery(&mut self, engine: &mut SynthEngine) -> bool {
        matches!(
            self.refresh_recovery_disposition(engine),
            SourceWorkerRenderDisposition::Fresh | SourceWorkerRenderDisposition::RecoveredReady
        )
    }

    pub fn refresh_recovery_disposition(
        &mut self,
        engine: &mut SynthEngine,
    ) -> SourceWorkerRenderDisposition {
        if self.health.status() != SourceWorkerHealth::DeadlineMiss {
            return if self.health.status() == SourceWorkerHealth::Healthy {
                SourceWorkerRenderDisposition::Fresh
            } else {
                SourceWorkerRenderDisposition::Fatal
            };
        }
        self.refresh_recovery_completions();
        if self.health.status() != SourceWorkerHealth::DeadlineMiss {
            return SourceWorkerRenderDisposition::Fatal;
        }
        if self.in_flight_mask != 0 {
            return SourceWorkerRenderDisposition::Recovering;
        }
        if self.completed_mask != 0b11 || !self.home_is_ready() {
            self.latch_completion_failure();
            return SourceWorkerRenderDisposition::Fatal;
        }
        let Some(stamp) = self.expected_stamp else {
            self.latch_completion_failure();
            return SourceWorkerRenderDisposition::Fatal;
        };
        if !self.recover_routing_tree_wave() {
            self.latch_completion_failure();
            return SourceWorkerRenderDisposition::Fatal;
        }
        engine.sample_clock = engine.sample_clock.saturating_add(stamp.frames as u64);
        self.routing_tree_reprime_pending = true;
        self.clear_recovery_state();
        if self.health.recover() {
            SourceWorkerRenderDisposition::RecoveredReady
        } else {
            SourceWorkerRenderDisposition::Fatal
        }
    }

    fn refresh_recovery_completions(&mut self) {
        for parity in 0..SOURCE_WORKER_COUNT {
            let worker_mask = 1 << parity;
            if self.in_flight_mask & worker_mask == 0 {
                continue;
            }
            match self.done_rxs[parity].try_recv() {
                Ok(completion) => self.accept_recovery_completion(parity, completion),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.latch_completion_failure();
                }
            }
        }
    }

    fn accept_recovery_completion(
        &mut self,
        channel_parity: usize,
        completion: super::CompletedEnvelope,
    ) {
        if !self.completion_is_valid(channel_parity, &completion) {
            self.latch_failed_completion(&completion);
            self.in_flight_mask &= !(1 << channel_parity);
            self.return_owner(completion.owner, false, channel_parity);
            return;
        }
        self.in_flight_mask &= !(1 << channel_parity);
        self.completed_mask |= 1 << channel_parity;
        self.return_owner(completion.owner, true, channel_parity);
    }

    fn recover_routing_tree_wave(&mut self) -> bool {
        let Some(mut first) = self.lease_home(0) else {
            return false;
        };
        let Some(mut second) = self.lease_home(1) else {
            first.return_fault();
            return false;
        };
        let valid = first
            .owner
            .as_ref()
            .is_some_and(|owner| owner.routing_tree.is_some())
            && second
                .owner
                .as_ref()
                .is_some_and(|owner| owner.routing_tree.is_some());
        if !valid {
            first.return_fault();
            second.return_fault();
            return false;
        }
        first.return_home();
        second.return_home();
        true
    }

    fn clear_recovery_state(&mut self) {
        self.expected_stamp = None;
        self.in_flight_mask = 0;
        self.completed_mask = 0;
        self.clear_routing_absolute_deadline();
    }
}
