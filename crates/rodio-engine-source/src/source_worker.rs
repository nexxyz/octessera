use realtime_engine::synth::SourceWorkerShutdown;
use std::thread::JoinHandle;

/// Waits for the reaper, which joins the workers once the source has been dropped.
pub struct EngineSourceWorkerShutdownOwner {
    reaper: JoinHandle<SourceWorkerShutdown>,
    #[cfg(all(test, feature = "routing-tree-executor"))]
    lifecycle_probe: crate::source_worker_reaper::ReaperLifecycleProbe,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EngineSourceWorkerShutdownError {
    ReaperThreadPanicked,
}

impl EngineSourceWorkerShutdownOwner {
    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn new(
        reaper: JoinHandle<SourceWorkerShutdown>,
        #[cfg(test)] lifecycle_probe: crate::source_worker_reaper::ReaperLifecycleProbe,
    ) -> Self {
        Self {
            reaper,
            #[cfg(test)]
            lifecycle_probe,
        }
    }

    #[cfg(all(test, feature = "routing-tree-executor"))]
    pub(crate) fn lifecycle_probe_for_test(
        &self,
    ) -> crate::source_worker_reaper::ReaperLifecycleProbe {
        self.lifecycle_probe.clone()
    }

    pub fn shutdown(self) -> SourceWorkerShutdown {
        self.try_shutdown()
            .expect("persistent source reaper completion")
    }

    pub fn try_shutdown(self) -> Result<SourceWorkerShutdown, EngineSourceWorkerShutdownError> {
        self.reaper
            .join()
            .map_err(|_| EngineSourceWorkerShutdownError::ReaperThreadPanicked)
    }
}
