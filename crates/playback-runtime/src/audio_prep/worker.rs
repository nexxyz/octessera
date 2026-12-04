use super::full_config::{apply_prepared_audio_config, prepare_full_config};
use super::owner::process_owner_request;
use super::preview::process_preview;
use super::results::{
    audio_config_failure, audio_prep_failure, audio_prep_success, audio_queue_failure,
    send_audio_prep_result, send_missing_samples, AudioPrepError,
};
use super::{
    AudioPrepHost, AudioPrepReceiver, AudioPrepRequest, AudioPrepShared, FullConfigRequest,
    OwnerRequest, PreviewRequest, AUDIO_PREP_QUEUE_CAPACITY,
};
use crate::HostMessage;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, PoisonError};

const PREP_DRAIN_BATCH: usize = 8;

/// Requests are prepared in queue order. A full config replaces every owner request queued before
/// it; while one prepares, owners and the latest preview queued behind it wait and then run in
/// queue order whether it applied or failed, and a newer full config restarts the preparation.
pub(super) struct AudioPrepWorker<H: AudioPrepHost> {
    rx: Receiver<AudioPrepRequest<H::SampleRoot>>,
    shared: Arc<AudioPrepShared<H::SampleRoot>>,
    host: H,
    result_tx: Sender<HostMessage>,
    pub(super) pending_owners: VecDeque<OwnerRequest<H::SampleRoot>>,
    pending_preview: Option<PreviewRequest<H::SampleRoot>>,
    taken: u64,
}

impl<H: AudioPrepHost> AudioPrepWorker<H> {
    pub(super) fn new(
        receiver: AudioPrepReceiver<H::SampleRoot>,
        host: H,
        result_tx: Sender<HostMessage>,
    ) -> Self {
        Self {
            rx: receiver.rx,
            shared: receiver.shared,
            host,
            result_tx,
            pending_owners: VecDeque::new(),
            pending_preview: None,
            taken: 0,
        }
    }

    pub(super) fn run(mut self) {
        loop {
            let request = match self.next_ready() {
                Some(request) => request,
                None => {
                    let Ok(request) = self.rx.recv() else {
                        break;
                    };
                    self.taken += 1;
                    request
                }
            };
            self.process(request);
        }
    }

    /// The preview held beside a full queue, else the next queued request. With neither it marks
    /// the worker drained before it waits, under the lock the queue holds an overflow preview
    /// under, so a preview cannot land unseen once the worker decides to sleep.
    pub(super) fn next_ready(&mut self) -> Option<AudioPrepRequest<H::SampleRoot>> {
        let mut latest = self
            .shared
            .preview_latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let request = latest
            .take()
            .map(AudioPrepRequest::SamplePreview)
            .or_else(|| self.rx.try_recv().ok());
        if request.is_some() {
            self.taken += 1;
        } else {
            self.shared.drained_at.store(self.taken, Ordering::SeqCst);
        }
        request
    }

    fn process(&mut self, request: AudioPrepRequest<H::SampleRoot>) {
        match request {
            AudioPrepRequest::FullConfig(full) => {
                self.shared
                    .latest_full_sequence
                    .fetch_max(full.sequence, Ordering::Release);
                self.handle_full_config(full);
            }
            AudioPrepRequest::Owner(owner) => self.owner(owner),
            AudioPrepRequest::SamplePreview(preview) => self.preview(preview),
        }
    }

    fn owner(&self, owner: OwnerRequest<H::SampleRoot>) {
        process_owner_request(&self.host, &self.shared, owner, &self.result_tx);
    }

    fn preview(&self, preview: PreviewRequest<H::SampleRoot>) {
        process_preview(&self.host, &self.shared, preview, &self.result_tx);
    }

    fn send(&self, result: crate::RuntimeStoreResult) {
        send_audio_prep_result(&self.result_tx, result);
    }

    fn handle_full_config(&mut self, mut full: FullConfigRequest<H::SampleRoot>) {
        loop {
            let mut prepared = match prepare_full_config(&self.host, &self.shared, &full) {
                Ok(prepared) => prepared,
                Err(AudioPrepError::Superseded) => {
                    self.drain_pending_requests(&mut full);
                    continue;
                }
                Err(AudioPrepError::InvalidConfig(error)) => {
                    let request_id = full.request_id.clone();
                    self.send(audio_config_failure(full.revision, request_id, error));
                    if self.run_pending(&mut full) {
                        continue;
                    }
                    return;
                }
                Err(AudioPrepError::Failed(error)) => {
                    let request_id = full.request_id.clone();
                    self.send(audio_prep_failure(full.revision, request_id, error));
                    if self.run_pending(&mut full) {
                        continue;
                    }
                    return;
                }
            };
            if self.drain_pending_requests(&mut full) {
                continue;
            }
            let missing_samples = std::mem::take(&mut prepared.missing_samples);
            match apply_prepared_audio_config(&self.host, &self.shared, prepared, full.generation) {
                Ok(()) => {
                    send_missing_samples(&self.result_tx, None, missing_samples);
                    self.send(audio_prep_success(full.revision, full.request_id.clone()));
                }
                Err(error) => {
                    self.send(audio_prep_failure(
                        full.revision,
                        full.request_id.clone(),
                        error,
                    ));
                }
            }
            if self.run_pending(&mut full) {
                continue;
            }
            return;
        }
    }

    /// Prepares the owners and preview that waited behind `full`, whether it applied or failed,
    /// in queue order; true when a newer full config arrived and has to be prepared instead.
    fn run_pending(&mut self, full: &mut FullConfigRequest<H::SampleRoot>) -> bool {
        loop {
            if self.drain_pending_requests(full) {
                return true;
            }
            let preview_first = self.pending_preview.as_ref().is_some_and(|preview| {
                self.pending_owners
                    .front()
                    .is_none_or(|owner| preview.sequence < owner.sequence())
            });
            if preview_first {
                let preview = self.pending_preview.take().expect("preview request exists");
                self.preview(preview);
            } else if let Some(owner) = self.pending_owners.pop_front() {
                self.owner(owner);
            } else {
                return false;
            }
        }
    }

    /// Takes a batch of queued requests: a full config replaces `full` and drops the owners
    /// waiting before it, owners wait in order, and a preview replaces the one waiting.
    pub(super) fn drain_pending_requests(
        &mut self,
        full: &mut FullConfigRequest<H::SampleRoot>,
    ) -> bool {
        let mut had_full = false;
        for _ in 0..PREP_DRAIN_BATCH {
            let Ok(request) = self.rx.try_recv() else {
                break;
            };
            self.taken += 1;
            match request {
                AudioPrepRequest::FullConfig(next) => {
                    self.shared
                        .latest_full_sequence
                        .fetch_max(next.sequence, Ordering::Release);
                    *full = next;
                    self.pending_owners.clear();
                    had_full = true;
                }
                AudioPrepRequest::Owner(owner) => {
                    if self.pending_work_len() >= AUDIO_PREP_QUEUE_CAPACITY {
                        self.send_capacity_exceeded();
                    } else {
                        self.pending_owners.push_back(owner);
                    }
                }
                AudioPrepRequest::SamplePreview(preview) => {
                    if self.pending_work_len() >= AUDIO_PREP_QUEUE_CAPACITY
                        && self.pending_preview.is_none()
                    {
                        self.send_capacity_exceeded();
                    } else {
                        self.pending_preview = Some(preview);
                    }
                }
            }
        }
        had_full
    }

    fn send_capacity_exceeded(&self) {
        self.send(audio_queue_failure(
            "audio preparation queue capacity exceeded".into(),
        ));
    }

    fn pending_work_len(&self) -> usize {
        self.pending_owners.len() + usize::from(self.pending_preview.is_some())
    }
}
