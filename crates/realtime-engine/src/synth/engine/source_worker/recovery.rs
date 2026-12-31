use super::super::source_worker_health::SourceWorkerHealth;
use super::super::source_worker_protocol::SourceWorkerRenderDisposition;
use super::super::SynthEngine;
use super::SourceWorkerRuntime;

impl SourceWorkerRuntime {
    pub fn refresh_recovery_disposition(
        &mut self,
        engine: &mut SynthEngine,
    ) -> SourceWorkerRenderDisposition {
        match self.health.status() {
            SourceWorkerHealth::DeadlineMiss => self.accept_available_completions(),
            SourceWorkerHealth::Healthy => return SourceWorkerRenderDisposition::Fresh,
            _ => return SourceWorkerRenderDisposition::Fatal,
        }
        if self.health.status() != SourceWorkerHealth::DeadlineMiss {
            return SourceWorkerRenderDisposition::Fatal;
        }
        if self.in_flight_mask != 0 {
            return SourceWorkerRenderDisposition::Recovering;
        }
        let Some(stamp) = self.expected_stamp.take().filter(|_| self.home_is_ready()) else {
            self.latch_completion_failure();
            return SourceWorkerRenderDisposition::Fatal;
        };
        engine.sample_clock = engine.sample_clock.saturating_add(stamp.frames as u64);
        self.routing_tree_reprime_pending = true;
        self.routing_absolute_deadline = None;
        if self.health.recover() {
            SourceWorkerRenderDisposition::RecoveredReady
        } else {
            SourceWorkerRenderDisposition::Fatal
        }
    }
}
