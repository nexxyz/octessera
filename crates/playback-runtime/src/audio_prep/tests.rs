use super::results::{audio_prep_failure, audio_prep_success, AudioPrepError};
use super::worker::AudioPrepWorker;
use super::*;
use crate::{RuntimeErrorCode, RuntimeErrorDomain, RuntimeOperation, RuntimeStoreResult};
use std::time::{Duration, Instant};

mod owner_preview_tests;

/// A host whose only loadable sample is `kick.wav`, and whose engine records what it is sent or
/// refuses it as stopped.
#[derive(Clone, Default)]
struct FakeHost {
    sent: Arc<Mutex<Vec<EngineEvent>>>,
    stopped: bool,
}

impl FakeHost {
    fn sent(&self) -> Vec<EngineEvent> {
        std::mem::take(&mut self.sent.lock().unwrap())
    }
}

impl AudioPrepHost for FakeHost {
    type SampleRoot = ();

    fn load_sample(&self, _: &(), path: &str) -> Result<SampleBuffer, SampleLoadError> {
        match path {
            "kick.wav" => Ok(SampleBuffer {
                samples: vec![0.0, 0.5].into(),
                channels: 1,
                sample_rate: 44_100,
            }),
            "long.wav" => Err(SampleLoadError::TooLong(path.into())),
            _ => Err(SampleLoadError::Unresolved(path.into())),
        }
    }

    fn send_prepared(&self, event: EngineEvent) -> Result<(), RuntimeAdapterError> {
        if self.stopped {
            return Err(RuntimeAdapterError::audio_thread_stopped(
                crate::RuntimeOperation::AudioCommand,
                "engine stopped".into(),
            ));
        }
        self.sent.lock().unwrap().push(event);
        Ok(())
    }
}

fn synth() -> Value {
    serde_json::json!({ "type": "synth" })
}

fn audio_config(master_volume: u8) -> Value {
    serde_json::json!({
        "masterVolume": master_volume,
        "instruments": [{ "type": "synth" }],
        "mixer": { "buses": [], "master": { "slots": [] } }
    })
}

fn full_request(sequence: u64, revision: u64) -> FullConfigRequest<()> {
    FullConfigRequest {
        sequence,
        revision,
        generation: revision,
        request_id: None,
        config: audio_config(70),
        samples: (),
    }
}

fn idle_worker(
    capacity: usize,
) -> (
    AudioPrepQueue<()>,
    AudioPrepWorker<FakeHost>,
    Receiver<HostMessage>,
) {
    let (queue, receiver) = audio_prep_channel_with_capacity(capacity);
    let (result_tx, result_rx) = mpsc::channel();
    let worker = AudioPrepWorker::new(receiver, FakeHost::default(), result_tx);
    (queue, worker, result_rx)
}

fn running_worker(host: &FakeHost) -> (AudioPrepQueue<()>, Receiver<HostMessage>) {
    let (queue, receiver) = audio_prep_channel();
    let (result_tx, result_rx) = mpsc::channel();
    let host = host.clone();
    std::thread::spawn(move || run_audio_prep_worker(receiver, host, result_tx));
    (queue, result_rx)
}

fn wait_drained(queue: &AudioPrepQueue<()>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !queue.is_drained() {
        assert!(Instant::now() < deadline, "audio prep worker never drained");
        std::thread::yield_now();
    }
}

fn results(rx: &Receiver<HostMessage>) -> Vec<RuntimeStoreResult> {
    rx.try_iter()
        .map(|message| match message {
            HostMessage::RuntimeResult { result } => result,
            other => panic!("unexpected prep message {other:?}"),
        })
        .collect()
}

#[test]
fn pending_owner_requests_preserve_order() {
    let (queue, mut worker, _) = idle_worker(AUDIO_PREP_QUEUE_CAPACITY);
    queue.enqueue_instrument_slot(2, 1, synth(), ()).unwrap();
    queue
        .enqueue_global_fx_slot(0, 2, "eq".into(), Default::default())
        .unwrap();

    assert!(!worker.drain_pending_requests(&mut full_request(0, 1)));
    assert!(matches!(
        worker.pending_owners.as_slices().0,
        [
            OwnerRequest::Instrument {
                instrument_slot: 2,
                generation: 1,
                ..
            },
            OwnerRequest::GlobalFx {
                slot_index: 0,
                generation: 2,
                ..
            },
        ]
    ));
}

#[test]
fn full_config_coalescing_drops_stale_dynamic_config_delta() {
    let (queue, mut worker, _) = idle_worker(AUDIO_PREP_QUEUE_CAPACITY);
    queue.enqueue_instrument_slot(0, 1, synth(), ()).unwrap();
    queue
        .enqueue_full_config(2, 2, None, audio_config(91), ())
        .unwrap();
    let mut full = full_request(0, 1);

    assert!(worker.drain_pending_requests(&mut full));
    assert_eq!((full.revision, full.generation), (2, 2));
    assert_eq!(full.config["masterVolume"], 91);
    assert!(worker.pending_owners.is_empty());
}

#[test]
fn prep_queue_reports_typed_overload_at_explicit_capacity() {
    let (queue, mut worker, result_rx) = idle_worker(AUDIO_PREP_QUEUE_CAPACITY * 2);
    for generation in 0..=AUDIO_PREP_QUEUE_CAPACITY as u64 {
        queue
            .enqueue_instrument_slot(0, generation, synth(), ())
            .unwrap();
    }
    for _ in 0..5 {
        assert!(!worker.drain_pending_requests(&mut full_request(0, 1)));
    }
    assert_eq!(worker.pending_owners.len(), AUDIO_PREP_QUEUE_CAPACITY);
    assert!(matches!(
        results(&result_rx).as_slice(),
        [RuntimeStoreResult::RuntimeFailure { error }]
            if error.domain == RuntimeErrorDomain::Audio
                && error.code == RuntimeErrorCode::OperationFailed
    ));
}

#[test]
fn prep_failure_is_identified_and_typed() {
    let result = audio_prep_failure(9, Some("audio-9".into()), "bad samples".into());
    assert!(matches!(
        result,
        RuntimeStoreResult::Identified {
            request_id,
            revision: Some(9),
            result,
        } if request_id == "audio-9" && matches!(result.as_ref(), RuntimeStoreResult::RuntimeFailure { error } if error.domain == RuntimeErrorDomain::Audio && error.code == RuntimeErrorCode::OperationFailed && error.operation == RuntimeOperation::AudioCommand)
    ));
}

#[test]
fn prep_success_is_identified_as_audio_command_success() {
    let result = audio_prep_success(10, Some("audio-10".into()));
    assert!(matches!(
        result,
        RuntimeStoreResult::Identified {
            request_id,
            revision: Some(10),
            result,
        } if request_id == "audio-10" && matches!(result.as_ref(), RuntimeStoreResult::OperationSucceeded { operation: RuntimeOperation::AudioCommand, .. })
    ));
}

#[test]
fn stale_audio_revision_is_cancellation() {
    assert!(matches!(
        full_config::ensure_current_audio_revision(4, 3),
        Err(AudioPrepError::Superseded)
    ));
}

#[test]
fn a_full_queue_refuses_without_blocking_and_keeps_the_accepted_revision() {
    let (queue, receiver) = audio_prep_channel::<()>();
    for revision in 0..AUDIO_PREP_QUEUE_CAPACITY as u64 {
        queue
            .enqueue_full_config(revision, revision, None, audio_config(70), ())
            .unwrap();
    }
    let full = queue
        .enqueue_full_config(99, 99, None, audio_config(70), ())
        .unwrap_err();
    assert_eq!(full.facts.code, RuntimeErrorCode::OperationFailed);
    assert_eq!(queue.config_revision(), 31);
    drop(receiver);
    let stopped = queue
        .enqueue_full_config(100, 100, None, audio_config(70), ())
        .unwrap_err();
    assert_eq!(stopped.facts.code, RuntimeErrorCode::AudioThreadFailed);
    assert_eq!(queue.config_revision(), 31);
}

#[test]
fn a_preview_press_on_a_full_prep_queue_replaces_the_waiting_one_instead_of_failing() {
    let (queue, _receiver) = audio_prep_channel_with_capacity::<()>(1);
    for path in ["a.wav", "b.wav", "c.wav"] {
        queue
            .enqueue_sample_preview(0, path.into(), 100, ())
            .unwrap();
    }

    let latest = queue.shared.preview_latest.lock().unwrap().take().unwrap();
    assert_eq!(latest.path, "c.wav");
    assert_eq!(latest.preview_token, 3);
}

#[test]
fn an_invalid_full_config_fails_identified_without_touching_state() {
    let host = FakeHost::default();
    let (queue, result_rx) = running_worker(&host);
    *queue.shared.sample_bank_signature.lock().unwrap() = "retained".into();
    queue
        .enqueue_full_config(
            7,
            7,
            Some("audio-7".into()),
            serde_json::json!({ "instruments": "invalid" }),
            (),
        )
        .unwrap();
    wait_drained(&queue);

    assert!(matches!(
        results(&result_rx).as_slice(),
        [RuntimeStoreResult::Identified { request_id, revision: Some(7), result }]
            if request_id == "audio-7" && matches!(result.as_ref(), RuntimeStoreResult::RuntimeFailure { error } if error.domain == RuntimeErrorDomain::Audio && error.code == RuntimeErrorCode::InvalidPayload && error.operation == RuntimeOperation::AudioCommand)
    ));
    assert!(host.sent().is_empty());
    assert_eq!(
        *queue.shared.sample_bank_signature.lock().unwrap(),
        "retained"
    );
    assert_eq!(queue.shared.generations.lock().unwrap().full, 0);
}

#[test]
fn a_full_config_sends_its_event_and_raises_every_generation() {
    let host = FakeHost::default();
    let (queue, result_rx) = running_worker(&host);
    queue
        .enqueue_full_config(8, 8, Some("audio-8".into()), audio_config(70), ())
        .unwrap();
    wait_drained(&queue);

    assert!(matches!(
        host.sent().as_slice(),
        [EngineEvent::SetPreparedAudioConfig { generation: 8, .. }]
    ));
    assert!(matches!(
        results(&result_rx).as_slice(),
        [RuntimeStoreResult::Identified { request_id, revision: Some(8), result }]
            if request_id == "audio-8" && matches!(result.as_ref(), RuntimeStoreResult::OperationSucceeded { operation: RuntimeOperation::AudioCommand, .. })
    ));
    let generations = queue.shared.generations.lock().unwrap();
    assert_eq!(
        (
            generations.full,
            generations.instrument[0],
            generations.sample[7]
        ),
        (8, 8, 8)
    );
}

#[test]
fn a_preview_waiting_beside_a_full_queue_plays_without_further_input() {
    let (queue, receiver) = audio_prep_channel();
    for generation in 0..AUDIO_PREP_QUEUE_CAPACITY as u64 {
        queue
            .enqueue_instrument_slot(0, generation, synth(), ())
            .unwrap();
    }
    queue
        .enqueue_sample_preview(0, "kick.wav".into(), 96, ())
        .unwrap();
    assert!(queue.shared.preview_latest.lock().unwrap().is_some());
    let host = FakeHost::default();
    let (result_tx, result_rx) = mpsc::channel();
    let worker_host = host.clone();
    std::thread::spawn(move || run_audio_prep_worker(receiver, worker_host, result_tx));
    wait_drained(&queue);

    assert!(results(&result_rx).iter().any(|result| matches!(
        result,
        RuntimeStoreResult::SamplePreviewStarted { path, .. } if path == "kick.wav"
    )));
    assert!(host
        .sent()
        .iter()
        .any(|event| matches!(event, EngineEvent::PreviewSample { .. })));
}

#[test]
fn a_request_the_worker_takes_before_its_send_is_counted_still_drains() {
    let (queue, mut worker, _) = idle_worker(AUDIO_PREP_QUEUE_CAPACITY);
    let owner = OwnerRequest::Instrument {
        sequence: 0,
        instrument_slot: 0,
        generation: 1,
        config: synth(),
        samples: (),
    };
    queue.tx.try_send(AudioPrepRequest::Owner(owner)).unwrap();

    assert!(worker.next_ready().is_some());
    assert!(worker.next_ready().is_none());
    queue
        .shared
        .accepted
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);

    assert!(queue.is_drained());
}

#[test]
fn a_preview_refused_by_a_queue_the_worker_has_since_emptied_wakes_the_worker() {
    let (queue, mut worker, _) = idle_worker(1);
    queue.enqueue_instrument_slot(0, 1, synth(), ()).unwrap();
    assert!(worker.next_ready().is_some());
    assert!(worker.next_ready().is_none());

    let preview = PreviewRequest {
        sequence: 1,
        instrument_slot: 0,
        path: "kick.wav".into(),
        velocity: 96,
        samples: (),
        preview_token: 1,
    };
    queue.hold_overflow_preview(preview).unwrap();

    assert!(queue.shared.preview_latest.lock().unwrap().is_none());
    assert!(!queue.is_drained());
    assert!(matches!(
        worker.next_ready(),
        Some(AudioPrepRequest::SamplePreview(preview)) if preview.path == "kick.wav"
    ));
    assert!(worker.next_ready().is_none());
    assert!(queue.is_drained());
}
