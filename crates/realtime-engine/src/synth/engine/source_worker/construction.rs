use super::super::routing_tree::worker::RoutingTreeOutputBlock;
use super::super::source_worker_load::SourceWorkerLoad;
use super::lifecycle::SourceWorkerLifecycle;
use super::SourceWorkerRuntime;
use std::sync::Arc;

impl SourceWorkerRuntime {
    pub(in super::super) fn new_routing_tree(
        lifecycle: &SourceWorkerLifecycle,
        sample_rate: u32,
        active_frames: usize,
    ) -> Option<Self> {
        let workers = &lifecycle.workers;
        Some(Self {
            work_txs: [
                workers[0].work_tx.as_ref()?.clone(),
                workers[1].work_tx.as_ref()?.clone(),
            ],
            #[cfg(test)]
            done_txs: [
                workers[0].done_tx.as_ref()?.clone(),
                workers[1].done_tx.as_ref()?.clone(),
            ],
            done_rxs: workers.each_ref().map(|worker| worker.done_rx.clone()),
            home_txs: lifecycle.home_txs.clone(),
            home_rxs: lifecycle.home_rxs.clone(),
            fault_txs: lifecycle.fault_txs.clone(),
            worker_exited: workers.each_ref().map(|worker| Arc::clone(&worker.exited)),
            #[cfg(any(test, feature = "test-support"))]
            jobs_started: workers
                .each_ref()
                .map(|worker| Arc::clone(&worker.jobs_started)),
            #[cfg(any(test, feature = "test-support"))]
            worker_pauses: lifecycle.worker_pause_controls_for_test(),
            #[cfg(any(test, feature = "test-support"))]
            worker_pause_entries: lifecycle.worker_pause_entry_controls_for_test(),
            runtime_close: Arc::clone(&lifecycle.runtime_close),
            health: Arc::clone(&lifecycle.health),
            runtime_generation: lifecycle.runtime_generation(),
            next_sequence: 0,
            expected_stamp: None,
            in_flight_mask: 0,
            completed_mask: 0,
            sample_rate,
            lookahead_frames: active_frames,
            routing_output_spares: std::array::from_fn(|_| RoutingTreeOutputBlock::new()),
            routing_output_stamp: None,
            routing_output_ready: false,
            routing_tree_reprime_pending: false,
            routing_absolute_deadline: None,
            #[cfg(any(test, feature = "test-support"))]
            routing_tree_probe: None,
            load: SourceWorkerLoad::new(active_frames, sample_rate),
            source_load_observations: std::array::from_fn(|_| None),
            #[cfg(any(test, feature = "test-support"))]
            deadline_override: None,
        })
    }
}
