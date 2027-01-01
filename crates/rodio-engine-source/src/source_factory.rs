use super::*;
use crossbeam_channel::bounded;

impl EngineSource {
    pub fn with_routing_tree_persistent_workers(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        block_frames: usize,
        load_tx: Option<AudioLoadStatusSender>,
        auto_start_loads: AutoStartLoads,
    ) -> Result<(Self, EngineSourceWorkerShutdownOwner), SourceWorkerSetupError> {
        Self::with_routing_tree_persistent_workers_impl(
            control_rx,
            sample_rate,
            block_frames,
            load_tx,
            auto_start_loads,
            None,
        )
    }

    /// `auto_start_loads` come from the board's audio profile for its Perf. Mode.
    pub fn with_routing_tree_persistent_workers_with_hook(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        block_frames: usize,
        load_tx: Option<AudioLoadStatusSender>,
        auto_start_loads: AutoStartLoads,
        start_hook: SourceWorkerStartHook,
    ) -> Result<(Self, EngineSourceWorkerShutdownOwner), SourceWorkerSetupError> {
        Self::with_routing_tree_persistent_workers_impl(
            control_rx,
            sample_rate,
            block_frames,
            load_tx,
            auto_start_loads,
            Some(start_hook),
        )
    }

    fn with_routing_tree_persistent_workers_impl(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        block_frames: usize,
        load_tx: Option<AudioLoadStatusSender>,
        auto_start_loads: AutoStartLoads,
        start_hook: Option<SourceWorkerStartHook>,
    ) -> Result<(Self, EngineSourceWorkerShutdownOwner), SourceWorkerSetupError> {
        Self::validate_routing_tree_block_frames(block_frames)?;
        Self::with_routing_tree_workers_on_engine(
            control_rx,
            sample_rate,
            block_frames,
            load_tx,
            Box::new(SynthEngine::with_auto_start_loads(
                sample_rate,
                auto_start_loads,
            )),
            start_hook,
        )
    }

    pub(crate) fn with_routing_tree_workers_on_engine(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        block_frames: usize,
        load_tx: Option<AudioLoadStatusSender>,
        mut engine: Box<SynthEngine>,
        start_hook: Option<SourceWorkerStartHook>,
    ) -> Result<(Self, EngineSourceWorkerShutdownOwner), SourceWorkerSetupError> {
        let (lifecycle, runtime) = match start_hook {
            Some(start_hook) => SourceWorkerLifecycle::start_routing_tree_prewarmed_with_hook(
                &mut engine,
                block_frames,
                start_hook,
            )?,
            None => SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, block_frames)?,
        };
        let (retired_tx, retired_rx) = bounded(RETIREMENT_QUEUE_CAPACITY);
        retired_audio_backlog::prefault_retirement_ring(&retired_tx, &retired_rx);
        let reaper = source_worker_reaper::spawn_persistent_reaper(
            lifecycle,
            retired_rx,
            #[cfg(test)]
            None,
        );
        let (shutdown_tx, shutdown_owner) = match reaper {
            Ok(reaper) => reaper,
            Err(lifecycle) => {
                drop(runtime);
                lifecycle.shutdown();
                return Err(SourceWorkerSetupError::RetirementReaperUnavailable);
            }
        };
        let mut source = Self::with_engine(
            control_rx,
            sample_rate,
            block_frames,
            load_tx,
            engine,
            retired_tx,
            shutdown_tx,
        );
        #[cfg(test)]
        let runtime = {
            let mut runtime = runtime;
            runtime.set_deadline_for_test(crate::test_hang_guard::TEST_HANG_GUARD);
            runtime
        };
        source.worker_runtime = Some(runtime);
        Ok((source, shutdown_owner))
    }

    fn validate_routing_tree_block_frames(
        block_frames: usize,
    ) -> Result<(), SourceWorkerSetupError> {
        if (MIN_BLOCK_FRAMES..=MAX_BLOCK_FRAMES).contains(&block_frames) {
            Ok(())
        } else {
            Err(SourceWorkerSetupError::InvalidBlockFrames {
                requested: block_frames,
                min: MIN_BLOCK_FRAMES,
                max: MAX_BLOCK_FRAMES,
            })
        }
    }
}
