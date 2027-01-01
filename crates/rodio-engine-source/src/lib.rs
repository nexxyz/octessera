mod audio_quantum;
mod block_refill;
mod control_drain;
mod late_timed_event_log;
mod latest_control_encoding;
mod latest_controls;
mod latest_momentary;
mod momentary_transport;
mod output_feedback;
mod pcm_mirror;
mod persistent_output;
mod queue;
mod queue_types;
mod retired_audio_backlog;
mod sample_decode;
mod sample_decode_cache;
#[cfg(feature = "routing-tree-executor")]
mod source_factory;
mod source_shutdown;
mod source_state;
mod source_worker;
mod source_worker_reaper;
mod telemetry;
#[cfg(test)]
mod test_hang_guard;
mod timed_events;

use audio_quantum::audio_render_quantum_frames;
#[cfg(test)]
use audio_quantum::resolve_audio_render_quantum_frames;
use crossbeam_channel::Sender;
pub use late_timed_event_log::{late_timed_events_counter, LateTimedEventLog};
pub use pcm_mirror::{
    new_pcm_mirror, PcmMirrorConsumer, PcmMirrorPair, PcmMirrorProducer, PcmMirrorProducers,
    PCM_MIRROR_CAPACITY_FRAMES, PCM_MIRROR_TARGET_OCCUPANCY_FRAMES,
};
use persistent_output::PreviousMasterQuantum;
pub use queue::{event_queue, EngineEventReceiver, EngineEventSender, QueueKind, QueueSendError};
pub use realtime_engine::synth::EngineEvent;
use realtime_engine::synth::{
    master_signal_tap, AutoStartLoads, RetiredAudioState, SignalTap, SourceWorkerHealth,
    SynthEngine, DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES,
};
#[cfg(feature = "routing-tree-executor")]
use realtime_engine::synth::{
    SourceWorkerLifecycle, SourceWorkerRuntime, SourceWorkerSetupError, SourceWorkerStartHook,
    SynthProfileSnapshot,
};
use retired_audio_backlog::RetirementStore;
pub use sample_decode::{decode_sample_file, sample_too_long};
pub use sample_decode_cache::{SampleDecodeCache, SampleDecodeCacheError};
#[cfg(test)]
use source_state::{RetiredAudioDropProbe, SourceOwnedDropProbe};
use source_state::{SourceOwned, SourceOwnedDropState};
pub use source_worker::{EngineSourceWorkerShutdownError, EngineSourceWorkerShutdownOwner};
pub use source_worker_reaper::SOURCE_REAPER_THREAD_NAME;
use std::sync::Arc;
use std::time::{Duration, Instant};
pub use telemetry::{audio_load_status_channel, AudioLoadStatusReceiver, AudioLoadStatusSender};
use telemetry::{DrainedControlEvents, EngineTelemetry};
pub use timed_events::LateTimedEvents;
use timed_events::TimedEvents;

const MIN_BLOCK_FRAMES: usize = 32;
const MAX_BLOCK_FRAMES: usize = 2048;
const OUTPUT_CHANNELS: usize = 2;
const LOAD_REPORT_INTERVAL: Duration = Duration::from_millis(100);
const RETIREMENT_QUEUE_CAPACITY: usize = 64;
const RETIREMENT_BACKLOG_CAPACITY: usize = 256;
/// Control events leave the last backlog place to what the renderer retires.
const RETIREMENT_CONTROL_BACKLOG_CAPACITY: usize = RETIREMENT_BACKLOG_CAPACITY - 1;

pub(crate) struct RetiredAudioItem {
    _state: Option<RetiredAudioState>,
    _event: Option<EngineEvent>,
    #[cfg(test)]
    pub(crate) _drop_probe: Option<RetiredAudioDropProbe>,
}

pub struct EngineSource {
    engine: SourceOwned<Box<SynthEngine>>,
    #[cfg(feature = "routing-tree-executor")]
    worker_runtime: Option<SourceWorkerRuntime>,
    control_rx: SourceOwned<EngineEventReceiver>,
    sample_rate: u32,
    block_frames: usize,
    #[cfg(feature = "routing-tree-executor")]
    cached_profile_snapshot: SynthProfileSnapshot,
    buf: SourceOwned<Vec<f32>>,
    left_buf: SourceOwned<Vec<f32>>,
    right_buf: SourceOwned<Vec<f32>>,
    idx: usize,
    load_tx: Option<AudioLoadStatusSender>,
    last_load_report: Instant,
    pending_load_status_after_fresh: bool,
    renders_offline: bool,
    output_restarts: u64,
    output_clipped: bool,
    telemetry: EngineTelemetry,
    retirement: SourceOwned<RetirementStore>,
    shutdown_tx: Option<Sender<SourceOwnedDropState>>,
    owner_generations: control_drain::OwnerGenerations,
    #[cfg(test)]
    source_owned_drop_probe: Option<SourceOwnedDropProbe>,
    #[cfg(test)]
    refill_generation: u64,
    #[cfg(all(test, feature = "routing-tree-executor"))]
    routing_tree_control_gate_calls: usize,
    persistent_output: PreviousMasterQuantum,
    timed: TimedEvents,
    mirror_producers: PcmMirrorProducers,
    signal_tap: &'static SignalTap,
}

impl EngineSource {
    pub fn new(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        auto_start_loads: AutoStartLoads,
    ) -> Self {
        Self::with_load_status_tx(control_rx, sample_rate, None, auto_start_loads)
    }

    /// `auto_start_loads` come from the board's audio profile for its Perf. Mode.
    pub fn with_block_frames(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        block_frames: usize,
        auto_start_loads: AutoStartLoads,
    ) -> Self {
        Self::with_config(
            control_rx,
            sample_rate,
            block_frames.clamp(MIN_BLOCK_FRAMES, MAX_BLOCK_FRAMES),
            None,
            auto_start_loads,
        )
    }

    pub fn resolve_block_frames(default_frames: usize) -> usize {
        audio_render_quantum_frames(default_frames)
    }

    pub fn block_frames(&self) -> usize {
        self.block_frames
    }

    pub fn lookahead_frames(&self) -> usize {
        #[cfg(feature = "routing-tree-executor")]
        if let Some(runtime) = &self.worker_runtime {
            return runtime.lookahead_frames();
        }
        0
    }

    pub fn source_worker_health(&self) -> SourceWorkerHealth {
        #[cfg(feature = "routing-tree-executor")]
        if let Some(runtime) = &self.worker_runtime {
            return runtime.health();
        }
        SourceWorkerHealth::Disabled
    }

    pub fn profile_snapshot(&self) -> realtime_engine::synth::SynthProfileSnapshot {
        #[cfg(feature = "routing-tree-executor")]
        if self.worker_runtime.is_some() {
            return self.cached_profile_snapshot;
        }
        self.engine.profile_snapshot()
    }

    pub fn with_load_status_tx(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        load_tx: Option<AudioLoadStatusSender>,
        auto_start_loads: AutoStartLoads,
    ) -> Self {
        Self::with_config(
            control_rx,
            sample_rate,
            audio_render_quantum_frames(DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES),
            load_tx,
            auto_start_loads,
        )
    }

    fn with_config(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        block_frames: usize,
        load_tx: Option<AudioLoadStatusSender>,
        auto_start_loads: AutoStartLoads,
    ) -> Self {
        let (retired_tx, shutdown_tx) = source_worker_reaper::spawn_inline_reaper();
        Self::with_engine(
            control_rx,
            sample_rate,
            block_frames,
            load_tx,
            Box::new(SynthEngine::with_auto_start_loads(
                sample_rate,
                auto_start_loads,
            )),
            retired_tx,
            shutdown_tx,
        )
    }

    fn with_engine(
        control_rx: EngineEventReceiver,
        sample_rate: u32,
        block_frames: usize,
        load_tx: Option<AudioLoadStatusSender>,
        engine: Box<SynthEngine>,
        retired_tx: Sender<RetiredAudioItem>,
        shutdown_tx: Sender<SourceOwnedDropState>,
    ) -> Self {
        Self {
            engine: SourceOwned::new(engine),
            #[cfg(feature = "routing-tree-executor")]
            worker_runtime: None,
            control_rx: SourceOwned::new(control_rx),
            sample_rate,
            block_frames,
            #[cfg(feature = "routing-tree-executor")]
            cached_profile_snapshot: SynthProfileSnapshot::default(),
            buf: SourceOwned::new(Vec::with_capacity(block_frames * OUTPUT_CHANNELS)),
            left_buf: SourceOwned::new(Vec::with_capacity(block_frames)),
            right_buf: SourceOwned::new(Vec::with_capacity(block_frames)),
            idx: 0,
            load_tx,
            last_load_report: Instant::now(),
            pending_load_status_after_fresh: false,
            renders_offline: false,
            output_restarts: 0,
            output_clipped: false,
            telemetry: EngineTelemetry::default(),
            retirement: SourceOwned::new(RetirementStore::new(retired_tx)),
            shutdown_tx: Some(shutdown_tx),
            owner_generations: control_drain::OwnerGenerations::default(),
            #[cfg(test)]
            source_owned_drop_probe: None,
            #[cfg(test)]
            refill_generation: 0,
            #[cfg(all(test, feature = "routing-tree-executor"))]
            routing_tree_control_gate_calls: 0,
            persistent_output: PreviousMasterQuantum::new(),
            timed: TimedEvents::new(sample_rate),
            mirror_producers: [None, None],
            signal_tap: master_signal_tap(),
        }
    }

    pub fn set_load_status_tx(&mut self, load_tx: Option<AudioLoadStatusSender>) {
        self.load_tx = load_tx;
    }

    pub fn set_pcm_mirror_producers(&mut self, producers: PcmMirrorProducers) {
        self.mirror_producers = producers;
    }

    /// Shares the count of timestamped events that arrived after their frame had been rendered.
    pub fn set_late_timed_events_counter(&mut self, counter: Arc<timed_events::LateTimedEvents>) {
        self.timed.late_events = SourceOwned::new(counter);
    }

    #[cfg(test)]
    pub(crate) fn set_signal_tap_for_test(&mut self, tap: &'static SignalTap) {
        self.signal_tap = tap;
        self.engine.set_signal_tap(tap);
    }

    #[cfg(test)]
    pub(crate) fn refill_generation_for_test(&self) -> u64 {
        self.refill_generation
    }
}

impl rodio::Source for EngineSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        OUTPUT_CHANNELS as u16
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod e2e_tests;

#[cfg(test)]
mod generation_tests;

#[cfg(test)]
mod idle_budget_tests;
