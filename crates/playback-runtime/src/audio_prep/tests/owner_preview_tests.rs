use super::super::owner::process_owner_request;
use super::super::preview::{prepare_sample_preview, process_preview};
use super::*;
use std::sync::atomic::Ordering;

fn sampler(path: &str) -> Value {
    serde_json::json!({
        "type": "sampler",
        "sample": { "slots": [{ "path": path }] }
    })
}

fn instrument(sequence: u64, generation: u64, config: Value) -> OwnerRequest<()> {
    OwnerRequest::Instrument {
        sequence,
        instrument_slot: 0,
        generation,
        config,
        samples: (),
    }
}

fn preview(path: &str, preview_token: u64) -> PreviewRequest<()> {
    PreviewRequest {
        sequence: 0,
        instrument_slot: 0,
        path: path.into(),
        velocity: 100,
        samples: (),
        preview_token,
    }
}

fn shared() -> Arc<AudioPrepShared<()>> {
    audio_prep_channel::<()>().0.shared
}

#[test]
fn a_stale_preview_is_dropped_without_a_failure_result() {
    let shared = shared();
    shared.preview_generation.store(2, Ordering::Release);
    let (result_tx, result_rx) = mpsc::channel();

    process_preview(
        &FakeHost::default(),
        &shared,
        preview("missing.wav", 1),
        &result_tx,
    );

    assert!(result_rx.try_recv().is_err());
}

#[test]
fn a_preview_still_loading_when_the_audio_is_silenced_never_sounds() {
    let (queue, _receiver) = audio_prep_channel::<()>();
    queue.shared.preview_generation.store(1, Ordering::Release);
    queue.drop_pending_preview();
    let host = FakeHost::default();
    let (result_tx, result_rx) = mpsc::channel();

    process_preview(&host, &queue.shared, preview("kick.wav", 1), &result_tx);

    assert!(result_rx.try_recv().is_err());
    assert!(host.sent().is_empty());
}

#[test]
fn a_current_preview_failure_is_reported_with_its_sample_code() {
    let shared = shared();
    shared.preview_generation.store(1, Ordering::Release);
    let (result_tx, result_rx) = mpsc::channel();

    process_preview(
        &FakeHost::default(),
        &shared,
        preview("long.wav", 1),
        &result_tx,
    );

    assert!(matches!(
        results(&result_rx).as_slice(),
        [RuntimeStoreResult::RuntimeFailure { error }]
            if error.domain == RuntimeErrorDomain::Sample
                && error.code == RuntimeErrorCode::Unsupported
                && error.operation == RuntimeOperation::SamplePreview
    ));
}

#[test]
fn a_preview_event_uses_the_sample_owner_generation_not_the_preview_token() {
    let shared = shared();
    shared.preview_generation.store(1, Ordering::Release);
    shared.generations.lock().unwrap().sample[0] = 7;
    let host = FakeHost::default();
    let (result_tx, result_rx) = mpsc::channel();

    process_preview(&host, &shared, preview("kick.wav", 1), &result_tx);

    assert!(matches!(
        host.sent().as_slice(),
        [EngineEvent::PreviewSample {
            instrument_slot: 0,
            generation: 7,
            ..
        }]
    ));
    assert!(matches!(
        results(&result_rx).as_slice(),
        [RuntimeStoreResult::SamplePreviewStarted { path, .. }] if path == "kick.wav"
    ));
}

#[test]
fn a_preview_keeps_the_sample_generation_after_a_non_sampler_replacement() {
    let shared = shared();
    let host = FakeHost::default();
    let (result_tx, _) = mpsc::channel();

    process_owner_request(
        &host,
        &shared,
        instrument(1, 11, sampler("kick.wav")),
        &result_tx,
    );
    process_owner_request(&host, &shared, instrument(2, 12, synth()), &result_tx);

    assert!(matches!(
        host.sent().as_slice(),
        [
            EngineEvent::SetPreparedInstrumentOwner {
                generation: 11,
                sample_bank: Some(_),
                ..
            },
            EngineEvent::SetPreparedInstrumentOwner {
                generation: 12,
                sample_bank: None,
                ..
            },
        ]
    ));
    let generation = shared.sample_owner_generation(0).unwrap();
    assert_eq!(generation, 11);
    let event = prepare_sample_preview(&host, 0, "kick.wav", 100, &(), generation).unwrap();
    assert!(matches!(
        event,
        EngineEvent::PreviewSample { generation: 11, .. }
    ));
}

#[test]
fn an_instrument_owner_replacement_publishes_one_owner_event_and_reports_its_samples() {
    let shared = shared();
    let host = FakeHost::default();
    let (result_tx, result_rx) = mpsc::channel();

    process_owner_request(
        &host,
        &shared,
        instrument(1, 4, sampler("kick.wav")),
        &result_tx,
    );
    assert!(matches!(
        host.sent().as_slice(),
        [EngineEvent::SetPreparedInstrumentOwner {
            generation: 4,
            sample_bank: Some(bank),
            ..
        }] if bank.slots[0].buffer.is_some()
    ));
    assert!(matches!(
        results(&result_rx).as_slice(),
        [RuntimeStoreResult::SamplesLoaded { instrument_slot: 0, paths }]
            if paths == &["kick.wav".to_string()]
    ));
    {
        let generations = shared.generations.lock().unwrap();
        assert_eq!((generations.instrument[0], generations.sample[0]), (4, 4));
    }

    *shared.sample_bank_signature.lock().unwrap() = "keep".into();
    process_owner_request(&host, &shared, instrument(2, 5, synth()), &result_tx);
    assert_eq!(host.sent().len(), 1);
    {
        let generations = shared.generations.lock().unwrap();
        assert_eq!((generations.instrument[0], generations.sample[0]), (5, 4));
    }
    assert_eq!(*shared.sample_bank_signature.lock().unwrap(), "keep");

    process_owner_request(
        &host,
        &shared,
        instrument(3, 6, sampler("missing.wav")),
        &result_tx,
    );
    assert!(matches!(
        host.sent().as_slice(),
        [EngineEvent::SetPreparedInstrumentOwner {
            generation: 6,
            sample_bank: Some(bank),
            ..
        }] if bank.slots[0].buffer.is_none()
    ));
    assert!(matches!(
        results(&result_rx).as_slice(),
        [RuntimeStoreResult::SamplesMissing { instrument_slot: Some(0), paths }]
            if paths == &["missing.wav".to_string()]
    ));
    assert_eq!(*shared.sample_bank_signature.lock().unwrap(), "");
}

#[test]
fn a_failed_owner_send_does_not_commit_owner_state() {
    let shared = shared();
    *shared.sample_bank_signature.lock().unwrap() = "previous".into();
    let host = FakeHost {
        stopped: true,
        ..FakeHost::default()
    };
    let (result_tx, result_rx) = mpsc::channel();

    process_owner_request(
        &host,
        &shared,
        instrument(1, 4, sampler("kick.wav")),
        &result_tx,
    );

    let generations = shared.generations.lock().unwrap();
    assert_eq!((generations.instrument[0], generations.sample[0]), (0, 0));
    assert_eq!(*shared.sample_bank_signature.lock().unwrap(), "previous");
    assert!(matches!(
        results(&result_rx).as_slice(),
        [RuntimeStoreResult::RuntimeFailure { error }]
            if error.domain == RuntimeErrorDomain::Audio
                && error.code == RuntimeErrorCode::AudioThreadFailed
                && error.operation == RuntimeOperation::AudioCommand
    ));
}

#[test]
fn an_owner_queued_before_a_full_config_is_dropped_unsent() {
    let shared = shared();
    shared.latest_full_sequence.store(5, Ordering::Release);
    let host = FakeHost::default();
    let (result_tx, result_rx) = mpsc::channel();

    process_owner_request(&host, &shared, instrument(4, 4, synth()), &result_tx);

    assert!(host.sent().is_empty());
    assert!(result_rx.try_recv().is_err());
}

#[test]
fn an_owner_waiting_behind_a_full_config_that_fails_is_still_prepared() {
    let (queue, receiver) = audio_prep_channel();
    queue
        .enqueue_full_config(1, 1, None, audio_config(70), ())
        .unwrap();
    let invalid = serde_json::json!({ "instruments": "invalid" });
    queue
        .enqueue_full_config(2, 2, Some("audio-2".into()), invalid, ())
        .unwrap();
    queue.enqueue_instrument_slot(0, 3, synth(), ()).unwrap();
    let host = FakeHost::default();
    let (result_tx, result_rx) = mpsc::channel();
    let worker_host = host.clone();
    std::thread::spawn(move || run_audio_prep_worker(receiver, worker_host, result_tx));
    wait_drained(&queue);

    assert!(matches!(
        results(&result_rx).as_slice(),
        [RuntimeStoreResult::Identified { request_id, revision: Some(2), .. }] if request_id == "audio-2"
    ));
    assert!(matches!(
        host.sent().as_slice(),
        [EngineEvent::SetPreparedInstrumentOwner { generation: 3, .. }]
    ));
}
