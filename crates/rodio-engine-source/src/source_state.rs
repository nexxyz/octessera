use crate::source_worker_reaper::SourceShutdownEnvelope;
use crate::{
    AudioLoadStatusSender, EngineEventReceiver, PcmMirrorProducers, RetiredAudioItem, SynthEngine,
};
use crossbeam_channel::Sender;
use realtime_engine::synth::RetiredAudioState;
#[cfg(feature = "routing-tree-executor")]
use realtime_engine::synth::{SourceWorkerRetirement, SourceWorkerRuntime};

pub(crate) struct SourceOwned<T>(Option<T>);

impl<T> SourceOwned<T> {
    pub(crate) fn new(value: T) -> Self {
        Self(Some(value))
    }

    pub(crate) fn take(&mut self) -> T {
        self.0.take().expect("source-owned state")
    }
}

impl<T> std::ops::Deref for SourceOwned<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref().expect("source-owned state")
    }
}

impl<T> std::ops::DerefMut for SourceOwned<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut().expect("source-owned state")
    }
}

pub(crate) struct EngineSlot(Option<Box<SynthEngine>>);

impl EngineSlot {
    pub(crate) fn new(engine: Box<SynthEngine>) -> Self {
        Self(Some(engine))
    }

    pub(crate) fn take(&mut self) -> Box<SynthEngine> {
        self.0.take().expect("source-owned engine")
    }
}

impl std::ops::Deref for EngineSlot {
    type Target = SynthEngine;

    fn deref(&self) -> &Self::Target {
        self.0.as_deref().expect("source-owned engine")
    }
}

impl std::ops::DerefMut for EngineSlot {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_deref_mut().expect("source-owned engine")
    }
}

pub(crate) struct SourceOwnedDropState {
    pub(crate) engine: Box<SynthEngine>,
    pub(crate) control_rx: EngineEventReceiver,
    pub(crate) buf: Vec<f32>,
    pub(crate) left_buf: Vec<f32>,
    pub(crate) right_buf: Vec<f32>,
    pub(crate) load_tx: Option<AudioLoadStatusSender>,
    pub(crate) retired_tx: Option<Sender<RetiredAudioItem>>,
    pub(crate) mirror_producers: PcmMirrorProducers,
    pub(crate) late_timed_events: std::sync::Arc<crate::LateTimedEvents>,
    #[cfg(feature = "routing-tree-executor")]
    pub(crate) worker_runtime: Option<SourceWorkerRuntime>,
    #[cfg(test)]
    pub(crate) drop_probe: Option<SourceOwnedDropProbe>,
}

impl Drop for SourceOwnedDropState {
    fn drop(&mut self) {
        let _ = (
            &self.engine,
            &self.control_rx,
            &self.buf,
            &self.left_buf,
            &self.right_buf,
            &self.load_tx,
            &self.retired_tx,
            &self.mirror_producers,
            &self.late_timed_events,
            #[cfg(feature = "routing-tree-executor")]
            &self.worker_runtime,
            #[cfg(test)]
            &self.drop_probe,
        );
    }
}

impl SourceOwnedDropState {
    pub(crate) fn close_retirement_channel(&mut self) {
        self.retired_tx.take();
    }

    #[cfg(feature = "routing-tree-executor")]
    pub(crate) fn retire_worker_runtime(&mut self) -> Option<SourceWorkerRetirement> {
        self.worker_runtime.take().map(SourceWorkerRuntime::retire)
    }
}

pub(crate) struct SourceRetirementChannels {
    pub(crate) retired_tx: Sender<RetiredAudioItem>,
    pub(crate) shutdown_tx: Sender<SourceShutdownEnvelope>,
}

#[cfg(test)]
pub(crate) struct RetiredAudioDropProbe {
    pub(crate) drop_tx: std::sync::mpsc::Sender<std::thread::ThreadId>,
}

#[cfg(test)]
impl Drop for RetiredAudioDropProbe {
    fn drop(&mut self) {
        let _ = self.drop_tx.send(std::thread::current().id());
    }
}

#[cfg(test)]
pub(crate) struct SourceOwnedDropProbe {
    pub(crate) drop_tx: std::sync::mpsc::Sender<std::thread::ThreadId>,
}

#[cfg(test)]
impl Drop for SourceOwnedDropProbe {
    fn drop(&mut self) {
        let _ = self.drop_tx.send(std::thread::current().id());
    }
}

pub(crate) fn drop_retired_item(item: RetiredAudioItem) {
    drop(item.state);
    drop(item.event);
    #[cfg(test)]
    drop(item.drop_probe);
}
