use super::super::super::source_worker_protocol::{
    RoutingTreeWork, SourceWorkerSetupError, SourceWorkerStartHook,
    ROUTING_TREE_WORKER_THREAD_NAMES,
};
use super::{CompletedEnvelope, OwnerEnvelope};
use crossbeam_channel::{Receiver, Sender};
use std::panic::{catch_unwind, AssertUnwindSafe};
#[cfg(any(test, feature = "test-support"))]
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

#[cfg(any(test, feature = "test-support"))]
mod test_controls;
#[cfg(any(test, feature = "test-support"))]
pub(in super::super) use test_controls::WorkerTestControls;

/// The thread ends with the owner it could not send back, if there is one.
pub(super) fn spawn(
    parity: usize,
    work_rx: Receiver<RoutingTreeWork>,
    done_tx: Sender<CompletedEnvelope>,
    ready_tx: Sender<Result<(), SourceWorkerSetupError>>,
    start_hook: Option<SourceWorkerStartHook>,
    #[cfg(any(test, feature = "test-support"))] test_controls: Arc<WorkerTestControls>,
) -> Result<JoinHandle<Option<OwnerEnvelope>>, SourceWorkerSetupError> {
    thread::Builder::new()
        .name(ROUTING_TREE_WORKER_THREAD_NAMES[parity].into())
        .spawn(move || {
            if start_hook.is_some_and(|start_hook| start_hook(parity).is_err()) {
                let _ = ready_tx.send(Err(SourceWorkerSetupError::WorkerSchedulingUnavailable {
                    parity,
                }));
                return None;
            }
            let _ = ready_tx.send(Ok(()));
            while let Ok(work) = work_rx.recv() {
                let completion = render(
                    work,
                    #[cfg(any(test, feature = "test-support"))]
                    &test_controls,
                );
                let render_ok = completion.render_ok;
                #[cfg(test)]
                if render_ok {
                    test_controls.reverse_completion.wait_for_turn(parity);
                }
                let unsent_owner = send_completion(&done_tx, completion);
                if unsent_owner.is_some() || !render_ok {
                    return unsent_owner;
                }
                #[cfg(test)]
                test_controls.reverse_completion.observe_send(parity);
            }
            None
        })
        .map_err(|_| SourceWorkerSetupError::WorkerThreadUnavailable)
}

fn render(
    mut work: RoutingTreeWork,
    #[cfg(any(test, feature = "test-support"))] test_controls: &WorkerTestControls,
) -> CompletedEnvelope {
    #[cfg(any(test, feature = "test-support"))]
    let should_panic = test_controls.start_job();
    let render_started_at = Instant::now();
    let render_result = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(any(test, feature = "test-support"))]
        if should_panic {
            panic!("routing-tree worker test panic");
        }
        #[cfg(test)]
        test_controls.delay_render();
        work.render()
    }));
    CompletedEnvelope {
        owner: work.owner,
        stamp: work.stamp,
        render_ok: matches!(render_result, Ok(Ok(()))),
        dsp_duration_ns: render_started_at
            .elapsed()
            .as_nanos()
            .min(u128::from(u64::MAX)) as u64,
    }
}

fn send_completion(
    done_tx: &Sender<CompletedEnvelope>,
    completion: CompletedEnvelope,
) -> Option<OwnerEnvelope> {
    done_tx
        .try_send(completion)
        .err()
        .map(|error| error.into_inner().owner)
}

#[cfg(test)]
mod tests;
