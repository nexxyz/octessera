//! The audio preparation worker both hosts run: it turns config, instrument, FX and preview
//! requests into prepared engine events off the realtime path. Hosts supply sample loading and
//! the engine queue through [`AudioPrepHost`].

mod full_config;
mod owner;
mod preview;
mod queue;
mod results;
mod sample_banks;
mod worker;

use crate::{HostMessage, RuntimeAdapterError, SampleLoadError};
use realtime_engine::synth::{EngineEvent, SampleBuffer, INSTRUMENT_SLOT_COUNT};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};

pub const AUDIO_PREP_QUEUE_CAPACITY: usize = 32;

/// What a host lends the worker: where its samples come from and how prepared events reach its
/// engine.
pub trait AudioPrepHost: Send + 'static {
    /// The sample location a request carries, as the host resolves it.
    type SampleRoot: Send + 'static;

    fn load_sample(
        &self,
        root: &Self::SampleRoot,
        path: &str,
    ) -> Result<SampleBuffer, SampleLoadError>;

    fn send_prepared(&self, event: EngineEvent) -> Result<(), RuntimeAdapterError>;
}

pub struct FullConfigRequest<R> {
    pub sequence: u64,
    pub revision: u64,
    pub generation: u64,
    pub request_id: Option<String>,
    pub config: Value,
    pub samples: R,
}

pub enum OwnerRequest<R> {
    Instrument {
        sequence: u64,
        instrument_slot: usize,
        generation: u64,
        config: Value,
        samples: R,
    },
    FxBus {
        sequence: u64,
        bus_index: usize,
        slot_index: usize,
        generation: u64,
        fx_type: String,
        params: BTreeMap<String, Value>,
    },
    GlobalFx {
        sequence: u64,
        slot_index: usize,
        generation: u64,
        fx_type: String,
        params: BTreeMap<String, Value>,
    },
}

pub struct PreviewRequest<R> {
    pub sequence: u64,
    pub instrument_slot: usize,
    pub path: String,
    pub velocity: u8,
    pub samples: R,
    pub preview_token: u64,
}

pub enum AudioPrepRequest<R> {
    FullConfig(FullConfigRequest<R>),
    Owner(OwnerRequest<R>),
    SamplePreview(PreviewRequest<R>),
}

#[derive(Clone, Default)]
struct AudioGenerationState {
    full: u64,
    instrument: [u64; INSTRUMENT_SLOT_COUNT],
    sample: [u64; INSTRUMENT_SLOT_COUNT],
}

/// State the enqueuing side and the worker share.
struct AudioPrepShared<R> {
    config_revision: AtomicU64,
    next_sequence: AtomicU64,
    latest_full_sequence: AtomicU64,
    preview_generation: AtomicU64,
    preview_latest: Mutex<Option<PreviewRequest<R>>>,
    generations: Mutex<AudioGenerationState>,
    sample_bank_signature: Mutex<String>,
    accepted: AtomicU64,
    drained_at: AtomicU64,
}

impl<R> AudioPrepShared<R> {
    fn sample_owner_generation(&self, instrument_slot: usize) -> Result<u64, String> {
        self.generations
            .lock()
            .map_err(|_| "audio generation state lock failed".to_string())
            .map(|generations| {
                generations
                    .sample
                    .get(instrument_slot)
                    .copied()
                    .unwrap_or_default()
            })
    }
}

/// The enqueuing side of the audio preparation worker.
pub struct AudioPrepQueue<R> {
    tx: SyncSender<AudioPrepRequest<R>>,
    shared: Arc<AudioPrepShared<R>>,
}

impl<R> Clone for AudioPrepQueue<R> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            shared: self.shared.clone(),
        }
    }
}

/// The worker's end of the queue, handed to [`run_audio_prep_worker`].
pub struct AudioPrepReceiver<R> {
    rx: Receiver<AudioPrepRequest<R>>,
    shared: Arc<AudioPrepShared<R>>,
}

impl<R> AudioPrepReceiver<R> {
    /// The next queued request, for tests that inspect what a host enqueued.
    #[cfg(any(test, feature = "test-support"))]
    pub fn recv_timeout(
        &self,
        timeout: std::time::Duration,
    ) -> Result<AudioPrepRequest<R>, mpsc::RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }
}

pub fn audio_prep_channel<R>() -> (AudioPrepQueue<R>, AudioPrepReceiver<R>) {
    audio_prep_channel_with_capacity(AUDIO_PREP_QUEUE_CAPACITY)
}

fn audio_prep_channel_with_capacity<R>(
    capacity: usize,
) -> (AudioPrepQueue<R>, AudioPrepReceiver<R>) {
    let (tx, rx) = mpsc::sync_channel(capacity);
    let shared = Arc::new(AudioPrepShared {
        config_revision: AtomicU64::new(0),
        next_sequence: AtomicU64::new(0),
        latest_full_sequence: AtomicU64::new(0),
        preview_generation: AtomicU64::new(0),
        preview_latest: Mutex::new(None),
        generations: Mutex::new(AudioGenerationState::default()),
        sample_bank_signature: Mutex::new(String::new()),
        accepted: AtomicU64::new(0),
        drained_at: AtomicU64::new(0),
    });
    (
        AudioPrepQueue {
            tx,
            shared: shared.clone(),
        },
        AudioPrepReceiver { rx, shared },
    )
}

/// Runs the worker on the calling thread until every queue handle is gone.
pub fn run_audio_prep_worker<H: AudioPrepHost>(
    receiver: AudioPrepReceiver<H::SampleRoot>,
    host: H,
    result_tx: Sender<HostMessage>,
) {
    worker::AudioPrepWorker::new(receiver, host, result_tx).run();
}

#[cfg(test)]
mod tests;
