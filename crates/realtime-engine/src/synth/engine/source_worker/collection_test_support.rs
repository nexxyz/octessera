use super::super::source_worker_protocol::SourceWorkerRenderDisposition;
use super::super::SynthEngine;
use super::*;

impl SourceWorkerRuntime {
    pub(crate) fn routing_tree_worker_outputs_for_test(
        &self,
        frame: usize,
    ) -> [(f32, f32); super::SOURCE_WORKER_COUNT] {
        self.routing_output_spares
            .each_ref()
            .map(|output| (output.left[frame], output.right[frame]))
    }

    pub(crate) fn collect_wait_for_test(&mut self, engine: &mut SynthEngine) -> bool {
        if self.health.status().is_recovering() {
            self.refresh_recovery_disposition(engine)
                == SourceWorkerRenderDisposition::RecoveredReady
        } else {
            self.expected_stamp.is_some() && self.collect_routing_tree_output(engine).is_some()
        }
    }
}
