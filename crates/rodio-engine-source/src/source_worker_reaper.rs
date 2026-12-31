#[cfg(feature = "routing-tree-executor")]
use crate::source_worker::EngineSourceWorkerShutdownOwner;
use crate::{RetiredAudioItem, SourceOwnedDropState};
use crossbeam_channel::{bounded, Receiver, Sender, TryRecvError};
#[cfg(feature = "routing-tree-executor")]
use realtime_engine::synth::SourceWorkerLifecycle;
#[cfg(all(test, feature = "routing-tree-executor"))]
use std::cell::RefCell;
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
#[cfg(all(test, feature = "routing-tree-executor"))]
use std::sync::atomic::AtomicUsize;
#[cfg(test)]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread::{self, JoinHandle};

const RETIRED_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(5);

#[cfg(all(test, feature = "routing-tree-executor"))]
#[derive(Clone)]
pub(crate) struct ReaperLifecycleProbe {
    starts: Arc<AtomicUsize>,
    exits: Arc<AtomicUsize>,
    started_tx: Sender<()>,
    started_rx: Receiver<()>,
}

#[cfg(all(test, feature = "routing-tree-executor"))]
impl ReaperLifecycleProbe {
    fn new() -> Self {
        let (started_tx, started_rx) = crossbeam_channel::unbounded();
        Self {
            starts: Arc::new(AtomicUsize::new(0)),
            exits: Arc::new(AtomicUsize::new(0)),
            started_tx,
            started_rx,
        }
    }

    fn start(&self) -> ReaperLifecycleExitGuard {
        self.starts.fetch_add(1, Ordering::AcqRel);
        let _ = self.started_tx.send(());
        ReaperLifecycleExitGuard(self.clone())
    }

    /// Blocks until the reaper thread has started.
    pub(crate) fn wait_for_start_for_test(&self) {
        self.started_rx
            .recv()
            .expect("the reaper thread signals its start");
    }

    pub(crate) fn starts_for_test(&self) -> usize {
        self.starts.load(Ordering::Acquire)
    }

    pub(crate) fn exits_for_test(&self) -> usize {
        self.exits.load(Ordering::Acquire)
    }
}

#[cfg(all(test, feature = "routing-tree-executor"))]
struct ReaperLifecycleExitGuard(ReaperLifecycleProbe);

#[cfg(all(test, feature = "routing-tree-executor"))]
impl Drop for ReaperLifecycleExitGuard {
    fn drop(&mut self) {
        self.0.exits.fetch_add(1, Ordering::AcqRel);
    }
}

pub const SOURCE_REAPER_THREAD_NAME: &str = "oct-src-reaper";

pub(crate) fn spawn_inline_reaper() -> (Sender<RetiredAudioItem>, Sender<SourceOwnedDropState>) {
    let (retired_tx, retired_rx) = bounded(super::RETIREMENT_QUEUE_CAPACITY);
    crate::retired_audio_backlog::prefault_retirement_ring(&retired_tx, &retired_rx);
    let (shutdown_tx, shutdown_rx) = bounded(1);
    let _ = spawn_reaper_thread(move || reap_until_source_drops(&shutdown_rx, retired_rx))
        .expect("inline source reaper");
    (retired_tx, shutdown_tx)
}

/// Hands the lifecycle back when the thread cannot start.
#[cfg(feature = "routing-tree-executor")]
pub(crate) fn spawn_persistent_reaper(
    lifecycle: SourceWorkerLifecycle,
    retired_rx: Receiver<RetiredAudioItem>,
    #[cfg(test)] hold: Option<Arc<AtomicBool>>,
) -> Result<
    (
        Sender<SourceOwnedDropState>,
        EngineSourceWorkerShutdownOwner,
    ),
    Box<SourceWorkerLifecycle>,
> {
    let (shutdown_tx, shutdown_rx) = bounded(1);
    let (lifecycle_tx, lifecycle_rx) = bounded::<SourceWorkerLifecycle>(1);
    #[cfg(test)]
    let lifecycle_probe = ReaperLifecycleProbe::new();
    #[cfg(test)]
    let reaper_probe = lifecycle_probe.clone();
    let reaper = spawn_reaper_thread(move || {
        #[cfg(test)]
        let _exit_guard = reaper_probe.start();
        #[cfg(test)]
        hold_for_test(hold.as_deref());
        reap_until_source_drops(&shutdown_rx, retired_rx);
        lifecycle_rx
            .recv()
            .expect("source worker lifecycle")
            .shutdown()
    });
    let Ok(reaper) = reaper else {
        return Err(Box::new(lifecycle));
    };
    let _ = lifecycle_tx.send(lifecycle);
    let owner = EngineSourceWorkerShutdownOwner::new(
        reaper,
        #[cfg(test)]
        lifecycle_probe,
    );
    Ok((shutdown_tx, owner))
}

#[cfg(test)]
fn hold_for_test(hold: Option<&AtomicBool>) {
    while hold.is_some_and(|hold| hold.load(Ordering::Acquire)) {
        std::hint::spin_loop();
    }
}

fn spawn_reaper_thread<T: Send + 'static>(
    run: impl FnOnce() -> T + Send + 'static,
) -> io::Result<JoinHandle<T>> {
    #[cfg(all(test, feature = "routing-tree-executor"))]
    if let Some(attempts) = FAIL_NEXT_REAPER_SPAWN.with(|failure| failure.borrow_mut().take()) {
        attempts.fetch_add(1, Ordering::AcqRel);
        return Err(io::Error::other("injected source reaper spawn failure"));
    }
    thread::Builder::new()
        .name(SOURCE_REAPER_THREAD_NAME.into())
        .spawn(run)
}

#[cfg(all(test, feature = "routing-tree-executor"))]
thread_local! {
    static FAIL_NEXT_REAPER_SPAWN: RefCell<Option<Arc<AtomicUsize>>> =
        const { RefCell::new(None) };
}

#[cfg(all(test, feature = "routing-tree-executor"))]
pub(crate) struct ReaperSpawnFailureGuard {
    attempts: Arc<AtomicUsize>,
}

#[cfg(all(test, feature = "routing-tree-executor"))]
pub(crate) fn fail_next_reaper_spawn_for_test() -> ReaperSpawnFailureGuard {
    let attempts = Arc::new(AtomicUsize::new(0));
    FAIL_NEXT_REAPER_SPAWN.with(|failure| failure.replace(Some(Arc::clone(&attempts))));
    ReaperSpawnFailureGuard { attempts }
}

#[cfg(all(test, feature = "routing-tree-executor"))]
impl Drop for ReaperSpawnFailureGuard {
    fn drop(&mut self) {
        FAIL_NEXT_REAPER_SPAWN.with(|failure| failure.replace(None));
    }
}

#[cfg(all(test, feature = "routing-tree-executor"))]
impl ReaperSpawnFailureGuard {
    pub(crate) fn attempts_for_test(&self) -> usize {
        self.attempts.load(Ordering::Acquire)
    }
}

#[cfg(test)]
pub(crate) fn spawn_inline_reaper_for_test() -> (
    Sender<RetiredAudioItem>,
    Sender<SourceOwnedDropState>,
    Arc<AtomicBool>,
    JoinHandle<()>,
) {
    let (retired_tx, retired_rx) = bounded(super::RETIREMENT_QUEUE_CAPACITY);
    let (shutdown_tx, shutdown_rx) = bounded(1);
    let hold_retired = Arc::new(AtomicBool::new(true));
    let thread_hold = Arc::clone(&hold_retired);
    let reaper = spawn_reaper_thread(move || {
        hold_for_test(Some(&thread_hold));
        reap_until_source_drops(&shutdown_rx, retired_rx);
    })
    .expect("inline test reaper");
    (retired_tx, shutdown_tx, hold_retired, reaper)
}

/// Frees what the audio thread retires, then what the dropped source hands over. A payload that
/// panics while it is freed must not take the rest with it.
fn reap_until_source_drops(
    shutdown_rx: &Receiver<SourceOwnedDropState>,
    retired_rx: Receiver<RetiredAudioItem>,
) {
    let wait = || wait_for_source_while_reaping(shutdown_rx, &retired_rx);
    let source_state = catch_unwind(AssertUnwindSafe(wait)).unwrap_or_else(|_| wait());
    if let Some(source_state) = source_state {
        source_state.free_after(retired_rx);
    }
}

// Poll rather than block: a receiver blocked on either channel registers a
// crossbeam waker, so the audio thread's try_send would take the waker mutex,
// issue a futex wake, and could free the waker entry.
fn wait_for_source_while_reaping(
    shutdown_rx: &Receiver<SourceOwnedDropState>,
    retired_rx: &Receiver<RetiredAudioItem>,
) -> Option<SourceOwnedDropState> {
    let mut retired_open = true;
    loop {
        while retired_open {
            match retired_rx.try_recv() {
                Ok(item) => drop(item),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => retired_open = false,
            }
        }
        match shutdown_rx.try_recv() {
            Ok(source_state) => return Some(source_state),
            Err(TryRecvError::Disconnected) => return None,
            Err(TryRecvError::Empty) => thread::sleep(RETIRED_POLL_INTERVAL),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{spawn_reaper_thread, SOURCE_REAPER_THREAD_NAME};

    #[test]
    fn reaper_thread_name_is_linux_visible_and_bounded() {
        assert!(SOURCE_REAPER_THREAD_NAME.len() <= 15);
        let reaper = spawn_reaper_thread(|| {}).unwrap();
        assert_eq!(reaper.thread().name(), Some(SOURCE_REAPER_THREAD_NAME));
        reaper.join().unwrap();
    }

    #[test]
    fn inline_reaper_thread_starts_named_and_exits_after_shutdown() {
        let (retired_tx, shutdown_tx, hold, reaper) = super::spawn_inline_reaper_for_test();
        assert_eq!(reaper.thread().name(), Some(SOURCE_REAPER_THREAD_NAME));
        hold.store(false, std::sync::atomic::Ordering::Release);
        drop((retired_tx, shutdown_tx));
        reaper.join().unwrap();
    }
}
