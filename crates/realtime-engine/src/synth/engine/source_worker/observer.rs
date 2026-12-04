use super::super::source_worker_protocol::SourceWorkerShutdown;
use super::owner::OwnerEnvelope;
use crossbeam_channel::Sender;
use std::cell::RefCell;
use std::thread;

pub type SourceWorkerOwnerIdentity = (usize, usize, usize, Option<usize>);

thread_local! {
    static SHUTDOWN_PROBE: RefCell<Option<Sender<(SourceWorkerShutdown, thread::ThreadId)>>> =
        const { RefCell::new(None) };
}

pub struct SourceWorkerShutdownProbeGuard;

pub fn install_source_worker_shutdown_probe_for_test(
    sender: Sender<(SourceWorkerShutdown, thread::ThreadId)>,
) -> SourceWorkerShutdownProbeGuard {
    SHUTDOWN_PROBE.with(|probe| probe.replace(Some(sender)));
    SourceWorkerShutdownProbeGuard
}

impl Drop for SourceWorkerShutdownProbeGuard {
    fn drop(&mut self) {
        SHUTDOWN_PROBE.with(|probe| probe.replace(None));
    }
}

pub(super) fn notify_shutdown_probe(shutdown: &SourceWorkerShutdown) {
    SHUTDOWN_PROBE.with(|probe| {
        if let Some(sender) = probe.borrow().as_ref() {
            let _ = sender.send((*shutdown, thread::current().id()));
        }
    });
}

/// The owner's parity, its routing bank's synth and sample lanes, and the first sample buffer
/// those lanes hold, so a test can tell whether the same owner came back.
pub(super) fn owner_identity(owner: &OwnerEnvelope) -> SourceWorkerOwnerIdentity {
    let bank = owner
        .routing_tree
        .as_ref()
        .and_then(|routing| routing.source_bank.as_deref());
    (
        owner.parity,
        bank.map_or(0, |bank| (&*bank.synth) as *const _ as usize),
        bank.map_or(0, |bank| (&*bank.sample) as *const _ as usize),
        bank.and_then(|bank| {
            bank.sample.iter().find_map(|voice| {
                voice
                    .buffer
                    .as_ref()
                    .map(|buffer| std::sync::Arc::as_ptr(&buffer.samples) as *const f32 as usize)
            })
        }),
    )
}
