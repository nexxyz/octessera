use crate::retired_audio_backlog::RetirementStore;
use crate::{
    AudioLoadStatusSender, EngineEventReceiver, PcmMirrorProducers, RetiredAudioItem, SynthEngine,
};
use crossbeam_channel::Receiver;
#[cfg(feature = "routing-tree-executor")]
use realtime_engine::synth::SourceWorkerRuntime;

/// A part of the source that its drop hands to the reaper instead of freeing it.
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

/// What a dropped source hands to the reaper; most of it only to be freed there.
pub(crate) struct SourceOwnedDropState {
    pub(crate) retirement: RetirementStore,
    #[cfg(feature = "routing-tree-executor")]
    pub(crate) worker_runtime: Option<SourceWorkerRuntime>,
    pub(crate) _engine: Box<SynthEngine>,
    pub(crate) _control_rx: EngineEventReceiver,
    pub(crate) _buffers: [Vec<f32>; 3],
    pub(crate) _load_tx: Option<AudioLoadStatusSender>,
    pub(crate) _mirror_producers: PcmMirrorProducers,
    pub(crate) _late_timed_events: std::sync::Arc<crate::LateTimedEvents>,
    #[cfg(test)]
    pub(crate) _drop_probe: Option<SourceOwnedDropProbe>,
}

impl SourceOwnedDropState {
    /// Closes the retirement channel, lets the workers end, frees what is still in the channel
    /// and then the rest.
    pub(crate) fn free_after(self, retired_rx: Receiver<RetiredAudioItem>) {
        drop(self.retirement.retired_tx);
        #[cfg(feature = "routing-tree-executor")]
        drop(self.worker_runtime);
        retired_rx.into_iter().for_each(drop);
    }
}

#[cfg(test)]
pub(crate) enum RetiredAudioDropProbe {
    Report(std::sync::mpsc::Sender<std::thread::ThreadId>),
    #[cfg(feature = "routing-tree-executor")]
    Panic,
}

#[cfg(test)]
impl Drop for RetiredAudioDropProbe {
    fn drop(&mut self) {
        match self {
            Self::Report(drop_tx) => {
                let _ = drop_tx.send(std::thread::current().id());
            }
            #[cfg(feature = "routing-tree-executor")]
            Self::Panic => panic!("retired payload drop panic"),
        }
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
