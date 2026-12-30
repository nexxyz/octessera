//! Runs an analysis off the runtime thread: a worker the runtime hands one job at a time and never
//! waits on, so a slow analysis only makes its readings rarer; the host can lower its priority.

use realtime_engine::synth::SignalTap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::Duration;

static WORKER_START: OnceLock<fn()> = OnceLock::new();
const STOP_CHECK: Duration = Duration::from_secs(1);

/// Sets what an analysis worker runs first on its own thread, such as lowering its scheduling
/// priority.
pub fn set_signal_analysis_worker_start(start: fn()) {
    let _ = WORKER_START.set(start);
}

/// What a worker does with the samples of one tap, and the state it keeps between jobs.
pub(in crate::native_runner) trait Analysis:
    Clone + Send + 'static
{
    const THREAD_NAME: &'static str;
    type Job: Copy + Send;
    type Reading: Clone + Send;

    fn new(tap: &'static SignalTap) -> Self;

    fn run(&mut self, job: Self::Job) -> Self::Reading;
}

/// A job or reading with the run it belongs to.
type OfRun<T> = (u64, T);

#[derive(Clone)]
pub(in crate::native_runner) enum Analyzer<A: Analysis> {
    /// Runs each job as it is submitted, so its reading is ready at once.
    #[cfg(test)]
    Inline {
        analysis: Box<A>,
        finished: Option<OfRun<A::Reading>>,
    },
    /// Hands each job to the worker thread, started by the first job; clones share it.
    Worker {
        tap: &'static SignalTap,
        worker: Option<Arc<WorkerHandle<A>>>,
    },
}

impl<A: Analysis> Analyzer<A> {
    #[cfg(test)]
    pub(in crate::native_runner) fn inline(tap: &'static SignalTap) -> Self {
        Self::Inline {
            analysis: Box::new(A::new(tap)),
            finished: None,
        }
    }

    /// A worker whose thread could not start.
    #[cfg(test)]
    pub(in crate::native_runner) fn unstarted(tap: &'static SignalTap) -> Self {
        let shared = Arc::new(Shared::new());
        shared.stopped.store(true, Ordering::Release);
        Self::Worker {
            tap,
            worker: Some(Arc::new(WorkerHandle { shared })),
        }
    }

    pub(in crate::native_runner) fn worker(tap: &'static SignalTap) -> Self {
        Self::Worker { tap, worker: None }
    }

    /// A worker whose thread runs before the first job.
    pub(in crate::native_runner) fn started(tap: &'static SignalTap) -> Self {
        Self::Worker {
            tap,
            worker: Some(WorkerHandle::spawn(tap)),
        }
    }

    /// Starts `job` of `run` if no submitted job waits or runs; whether it started. The worker's
    /// lock is only tried, never waited for.
    pub(in crate::native_runner) fn try_submit(&mut self, run: u64, job: A::Job) -> bool {
        match self {
            #[cfg(test)]
            Self::Inline { analysis, finished } => {
                *finished = Some((run, analysis.run(job)));
                true
            }
            Self::Worker { tap, worker } => {
                let worker = worker.get_or_insert_with(|| WorkerHandle::spawn(tap));
                let Some(mut slot) = worker.shared.try_lock() else {
                    return false;
                };
                if slot.job.is_some() || slot.busy {
                    return false;
                }
                slot.job = Some((run, job));
                drop(slot);
                worker.shared.wake.notify_one();
                true
            }
        }
    }

    /// Waits until the worker sleeps with no job, so a test sees each reading without timing.
    #[cfg(test)]
    pub(in crate::native_runner) fn wait_idle(&self) {
        let Self::Worker {
            worker: Some(worker),
            ..
        } = self
        else {
            return;
        };
        loop {
            let slot = worker.shared.lock();
            if slot.parked && slot.job.is_none() {
                return;
            }
            drop(slot);
            std::thread::yield_now();
        }
    }

    /// Whether the worker could not start, so no reading will come.
    pub(in crate::native_runner) fn failed(&self) -> bool {
        match self {
            #[cfg(test)]
            Self::Inline { .. } => false,
            Self::Worker { worker, .. } => worker
                .as_ref()
                .is_some_and(|worker| worker.shared.stopped.load(Ordering::Acquire)),
        }
    }

    /// The newest finished reading of `run`, once; readings of earlier runs are dropped.
    pub(in crate::native_runner) fn take(&mut self, run: u64) -> Option<A::Reading> {
        let finished = match self {
            #[cfg(test)]
            Self::Inline { finished, .. } => finished.take(),
            Self::Worker { worker, .. } => worker.as_ref()?.shared.try_lock()?.finished.take(),
        };
        finished.and_then(|(of, reading)| (of == run).then_some(reading))
    }
}

pub(in crate::native_runner) struct WorkerHandle<A: Analysis> {
    shared: Arc<Shared<A>>,
}

struct Shared<A: Analysis> {
    slot: Mutex<Slot<A>>,
    wake: Condvar,
    stopped: AtomicBool,
}

struct Slot<A: Analysis> {
    job: Option<OfRun<A::Job>>,
    busy: bool,
    /// The worker waits for a job and holds no lock.
    parked: bool,
    finished: Option<OfRun<A::Reading>>,
}

impl<A: Analysis> Shared<A> {
    fn new() -> Self {
        Self {
            slot: Mutex::new(Slot {
                job: None,
                busy: false,
                parked: false,
                finished: None,
            }),
            wake: Condvar::new(),
            stopped: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Slot<A>> {
        self.slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn try_lock(&self) -> Option<MutexGuard<'_, Slot<A>>> {
        match self.slot.try_lock() {
            Ok(slot) => Some(slot),
            Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}

impl<A: Analysis> WorkerHandle<A> {
    fn spawn(tap: &'static SignalTap) -> Arc<Self> {
        let shared = Arc::new(Shared::new());
        let thread_shared = Arc::clone(&shared);
        let spawned = std::thread::Builder::new()
            .name(A::THREAD_NAME.into())
            .spawn(move || work(&thread_shared, A::new(tap)));
        if let Err(error) = spawned {
            eprintln!("{} worker failed to start: {error}", A::THREAD_NAME);
            shared.stopped.store(true, Ordering::Release);
        }
        Arc::new(Self { shared })
    }
}

/// Never waits for the idle-priority worker's lock; the worker sees the stop within a second
/// even when it misses the wake.
impl<A: Analysis> Drop for WorkerHandle<A> {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Release);
        self.shared.wake.notify_one();
    }
}

fn work<A: Analysis>(shared: &Shared<A>, mut analysis: A) {
    if let Some(start) = WORKER_START.get() {
        start();
    }
    let mut slot = shared.lock();
    loop {
        if shared.stopped.load(Ordering::Acquire) {
            return;
        }
        let Some((run, job)) = slot.job.take() else {
            slot.parked = true;
            slot = shared
                .wake
                .wait_timeout(slot, STOP_CHECK)
                .map_or_else(|poisoned| poisoned.into_inner().0, |(slot, _)| slot);
            slot.parked = false;
            continue;
        };
        slot.busy = true;
        drop(slot);
        let reading = analysis.run(job);
        slot = shared.lock();
        slot.busy = false;
        let unread = slot.finished.replace((run, reading));
        drop(slot);
        drop(unread);
        slot = shared.lock();
    }
}

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;
