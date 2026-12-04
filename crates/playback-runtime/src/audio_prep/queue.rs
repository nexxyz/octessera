use super::{AudioPrepQueue, AudioPrepRequest, FullConfigRequest, OwnerRequest, PreviewRequest};
use crate::RuntimeAdapterError;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::mpsc::TrySendError;

impl<R> AudioPrepQueue<R> {
    pub fn config_revision(&self) -> u64 {
        self.shared.config_revision.load(Ordering::SeqCst)
    }

    /// Drops a sample preview still loading, as a silence ends the one already sounding.
    pub fn drop_pending_preview(&self) {
        self.shared
            .preview_generation
            .fetch_add(1, Ordering::AcqRel);
    }

    /// Whether the worker has prepared everything it was handed, its events sent to the engine
    /// and its results sent: it waits idle having taken as many requests as were accepted.
    pub fn is_drained(&self) -> bool {
        self.shared.drained_at.load(Ordering::SeqCst) == self.shared.accepted.load(Ordering::SeqCst)
    }

    fn next_sequence(&self) -> u64 {
        self.shared.next_sequence.fetch_add(1, Ordering::Relaxed)
    }

    fn accept(&self) {
        self.shared.accepted.fetch_add(1, Ordering::SeqCst);
    }

    fn send(&self, request: AudioPrepRequest<R>, what: &str) -> Result<(), RuntimeAdapterError> {
        self.tx
            .try_send(request)
            .map(|()| self.accept())
            .map_err(|error| queue_error(error, what))
    }

    pub fn enqueue_full_config(
        &self,
        revision: u64,
        generation: u64,
        request_id: Option<String>,
        config: Value,
        samples: R,
    ) -> Result<(), RuntimeAdapterError> {
        let previous = self
            .shared
            .config_revision
            .fetch_max(revision, Ordering::AcqRel);
        let sequence = self.next_sequence();
        let request = AudioPrepRequest::FullConfig(FullConfigRequest {
            sequence,
            revision,
            generation,
            request_id,
            config,
            samples,
        });
        match self.send(request, "full audio configuration") {
            Ok(()) => {
                self.shared
                    .latest_full_sequence
                    .fetch_max(sequence, Ordering::Release);
                Ok(())
            }
            Err(error) => {
                let _ = self.shared.config_revision.compare_exchange(
                    revision.max(previous),
                    previous,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );
                Err(error)
            }
        }
    }

    pub fn enqueue_instrument_slot(
        &self,
        instrument_slot: usize,
        generation: u64,
        config: Value,
        samples: R,
    ) -> Result<(), RuntimeAdapterError> {
        let request = OwnerRequest::Instrument {
            sequence: self.next_sequence(),
            instrument_slot,
            generation,
            config,
            samples,
        };
        self.send(AudioPrepRequest::Owner(request), "instrument configuration")
    }

    pub fn enqueue_fx_bus_slot(
        &self,
        bus_index: usize,
        slot_index: usize,
        generation: u64,
        fx_type: String,
        params: BTreeMap<String, Value>,
    ) -> Result<(), RuntimeAdapterError> {
        let request = OwnerRequest::FxBus {
            sequence: self.next_sequence(),
            bus_index,
            slot_index,
            generation,
            fx_type,
            params,
        };
        self.send(AudioPrepRequest::Owner(request), "FX bus configuration")
    }

    pub fn enqueue_global_fx_slot(
        &self,
        slot_index: usize,
        generation: u64,
        fx_type: String,
        params: BTreeMap<String, Value>,
    ) -> Result<(), RuntimeAdapterError> {
        let request = OwnerRequest::GlobalFx {
            sequence: self.next_sequence(),
            slot_index,
            generation,
            fx_type,
            params,
        };
        self.send(AudioPrepRequest::Owner(request), "global FX configuration")
    }

    /// A preview pressed while the queue is full replaces the one already waiting.
    pub fn enqueue_sample_preview(
        &self,
        instrument_slot: usize,
        path: String,
        velocity: u8,
        samples: R,
    ) -> Result<(), RuntimeAdapterError> {
        let preview_token = self
            .shared
            .preview_generation
            .fetch_add(1, Ordering::AcqRel)
            + 1;
        let request = PreviewRequest {
            sequence: self.next_sequence(),
            instrument_slot,
            path,
            velocity,
            samples,
            preview_token,
        };
        match self.tx.try_send(AudioPrepRequest::SamplePreview(request)) {
            Ok(()) => {
                self.accept();
                Ok(())
            }
            Err(TrySendError::Full(AudioPrepRequest::SamplePreview(request))) => {
                self.hold_overflow_preview(request)
            }
            Err(error) => Err(queue_error(error, "sample preview")),
        }
    }

    /// Sends the preview again under the lock the worker checks before it waits, and keeps it
    /// beside the queue only while the queue is still full, so it never waits on a sleeping worker.
    pub(super) fn hold_overflow_preview(
        &self,
        request: PreviewRequest<R>,
    ) -> Result<(), RuntimeAdapterError> {
        let Ok(mut latest) = self.shared.preview_latest.lock() else {
            return Err(queue_error(TrySendError::Full(()), "sample preview"));
        };
        match self.tx.try_send(AudioPrepRequest::SamplePreview(request)) {
            Ok(()) => {}
            Err(TrySendError::Full(AudioPrepRequest::SamplePreview(request))) => {
                if latest.replace(request).is_some() {
                    return Ok(());
                }
            }
            Err(error) => return Err(queue_error(error, "sample preview")),
        }
        self.accept();
        Ok(())
    }
}

fn queue_error<T>(error: TrySendError<T>, what: &str) -> RuntimeAdapterError {
    match error {
        TrySendError::Full(_) => RuntimeAdapterError::audio_preparation_queue_full(what),
        TrySendError::Disconnected(_) => {
            RuntimeAdapterError::audio_preparation_queue_disconnected(what)
        }
    }
}
