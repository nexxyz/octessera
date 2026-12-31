pub const ROUTING_TREE_WORKER_THREAD_NAMES: [&str; 2] = ["oct-dsp-tree-0", "oct-dsp-tree-1"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceWorkerRenderDisposition {
    Fresh,
    NewlyMissed,
    Recovering,
    RecoveredReady,
    Fatal,
}

#[cfg(feature = "routing-tree-executor")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkStamp {
    pub quantum_sequence: u64,
    pub frames: usize,
    pub base_sample_clock: u64,
}

#[cfg(feature = "routing-tree-executor")]
pub(super) use super::source_worker::owner::RoutingTreeWork;

pub type SourceWorkerStartHook = fn(usize) -> Result<(), ()>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceWorkerShutdown {
    pub joined_workers: usize,
    pub destroyed_owner_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(feature = "routing-tree-executor")]
pub enum SourceWorkerSetupError {
    WorkerSchedulingUnavailable {
        parity: usize,
    },
    InvalidBlockFrames {
        requested: usize,
        min: usize,
        max: usize,
    },
    PrewarmFailed,
    WorkerThreadUnavailable,
    RetirementReaperUnavailable,
    RoutingTreeAdmissionUnavailable,
}
