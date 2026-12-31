use super::super::routing_tree::worker::RoutingTreeOutputBlock;
use super::super::source_worker_health::{SourceWorkerHealth, SourceWorkerHealthState};
use super::super::source_worker_load::SourceWorkerLoad;
use super::super::source_worker_protocol::{
    SourceWorkerSetupError, SourceWorkerShutdown, SourceWorkerStartHook,
};
pub(in crate::synth::engine) use super::owner::{CompletedEnvelope, OwnerEnvelope};
use super::{SourceWorkerRuntime, SOURCE_WORKER_COUNT};
use crossbeam_channel::{bounded, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;

mod worker;
#[cfg(any(test, feature = "test-support"))]
pub(super) use worker::WorkerTestControls;

/// Joins the two worker threads and frees what they own, off the audio thread. The workers end
/// once the runtime, which sends them their work, is dropped.
pub struct SourceWorkerLifecycle {
    joins: [Option<JoinHandle<Option<OwnerEnvelope>>>; SOURCE_WORKER_COUNT],
    done_rxs: [Receiver<CompletedEnvelope>; SOURCE_WORKER_COUNT],
    home_rxs: [Receiver<OwnerEnvelope>; SOURCE_WORKER_COUNT],
    fault_rxs: [Receiver<OwnerEnvelope>; SOURCE_WORKER_COUNT],
    #[cfg(any(test, feature = "test-support"))]
    test_controls: [Arc<WorkerTestControls>; SOURCE_WORKER_COUNT],
}

impl SourceWorkerLifecycle {
    /// Starts both workers and waits until the start hook has scheduled them.
    pub(in crate::synth::engine) fn start(
        start_hook: Option<SourceWorkerStartHook>,
        sample_rate: u32,
        lookahead_frames: usize,
    ) -> Result<(Self, SourceWorkerRuntime), SourceWorkerSetupError> {
        let (work_txs, work_rxs) = mailboxes();
        let (done_txs, done_rxs) = mailboxes();
        let (home_txs, home_rxs) = mailboxes();
        let (fault_txs, fault_rxs) = mailboxes();
        let (ready_txs, ready_rxs) = mailboxes();
        #[cfg(any(test, feature = "test-support"))]
        let test_controls = WorkerTestControls::for_both_workers();
        let mut lifecycle = Self {
            joins: [None, None],
            done_rxs: done_rxs.clone(),
            home_rxs: home_rxs.clone(),
            fault_rxs,
            #[cfg(any(test, feature = "test-support"))]
            test_controls: test_controls.clone(),
        };
        let runtime = SourceWorkerRuntime {
            work_txs,
            done_rxs,
            home_txs,
            home_rxs,
            fault_txs,
            #[cfg(any(test, feature = "test-support"))]
            test_controls,
            health: Arc::new(SourceWorkerHealthState::new(SourceWorkerHealth::Healthy)),
            next_sequence: 0,
            expected_stamp: None,
            in_flight_mask: 0,
            completed_mask: 0,
            sample_rate,
            lookahead_frames,
            routing_output_spares: std::array::from_fn(|_| RoutingTreeOutputBlock::new()),
            routing_output_stamp: None,
            routing_output_ready: false,
            routing_tree_reprime_pending: false,
            routing_absolute_deadline: None,
            #[cfg(any(test, feature = "test-support"))]
            routing_tree_probe: None,
            load: SourceWorkerLoad::new(lookahead_frames, sample_rate),
            quantum_busy_ns: [0; SOURCE_WORKER_COUNT],
            #[cfg(any(test, feature = "test-support"))]
            deadline_override: None,
        };
        let channels = work_rxs.into_iter().zip(done_txs).zip(ready_txs);
        for (parity, ((work_rx, done_tx), ready_tx)) in channels.enumerate() {
            lifecycle.joins[parity] = Some(worker::spawn(
                parity,
                work_rx,
                done_tx,
                ready_tx,
                start_hook,
                #[cfg(any(test, feature = "test-support"))]
                Arc::clone(&lifecycle.test_controls[parity]),
            )?);
        }
        for ready_rx in ready_rxs {
            if let Err(error) = ready_rx
                .recv()
                .unwrap_or(Err(SourceWorkerSetupError::PrewarmFailed))
            {
                drop(runtime);
                lifecycle.shutdown();
                return Err(error);
            }
        }
        Ok((lifecycle, runtime))
    }

    pub fn shutdown(mut self) -> SourceWorkerShutdown {
        let shutdown = self.join_workers_and_free_owners();
        #[cfg(any(test, feature = "test-support"))]
        super::observer::notify_shutdown_probe(&shutdown);
        shutdown
    }

    fn join_workers_and_free_owners(&mut self) -> SourceWorkerShutdown {
        let mut joined_workers = 0;
        let mut unsent_owners = [None, None];
        for (join, unsent_owner) in self.joins.iter_mut().zip(&mut unsent_owners) {
            if let Some(Ok(owner)) = join.take().map(JoinHandle::join) {
                joined_workers += 1;
                *unsent_owner = owner;
            }
        }
        let done = self.done_rxs.iter().flat_map(Receiver::try_iter);
        let home = self.home_rxs.iter().flat_map(Receiver::try_iter);
        let fault = self.fault_rxs.iter().flat_map(Receiver::try_iter);
        let destroyed_owner_count = unsent_owners
            .into_iter()
            .flatten()
            .chain(done.map(|completion| completion.owner))
            .chain(home)
            .chain(fault)
            .count();
        SourceWorkerShutdown {
            joined_workers,
            destroyed_owner_count,
        }
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn set_panic_on_job_for_test(&self, parity: usize) {
        self.test_controls[parity].panic_on_next_job();
    }

    #[cfg(test)]
    pub(crate) fn set_reverse_completion_for_test(&self, enabled: bool) {
        self.test_controls[0].reverse_completion.set(enabled);
    }

    #[cfg(test)]
    pub(crate) fn take_reverse_completion_order_for_test(&self) -> Vec<usize> {
        self.test_controls[0].reverse_completion.take_order()
    }
}

impl Drop for SourceWorkerLifecycle {
    fn drop(&mut self) {
        self.join_workers_and_free_owners();
    }
}

type Mailboxes<T> = (
    [Sender<T>; SOURCE_WORKER_COUNT],
    [Receiver<T>; SOURCE_WORKER_COUNT],
);

fn mailboxes<T>() -> Mailboxes<T> {
    let [(first_tx, first_rx), (second_tx, second_rx)] = std::array::from_fn(|_| bounded(1));
    ([first_tx, second_tx], [first_rx, second_rx])
}
