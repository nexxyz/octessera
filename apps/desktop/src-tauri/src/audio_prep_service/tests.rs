use super::*;
use playback_runtime::{RuntimeErrorCode, RuntimeErrorDomain, RuntimeStoreResult};
use rodio_engine_source::{event_queue, EngineEventReceiver};

const KICK: &str = "samples/Drum/kick/347166__dvbeats__kick-drum-1.wav";

fn sampler(path: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "sampler",
        "sample": { "slots": [{ "path": path }] }
    })
}

fn settled_results(
    control: &DesktopAudioControl,
    results: &Receiver<HostMessage>,
) -> Vec<RuntimeStoreResult> {
    let deadline = std::time::Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while !control.is_drained() {
        assert!(
            std::time::Instant::now() < deadline,
            "audio prep never settled"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    results
        .try_iter()
        .map(|message| match message {
            HostMessage::RuntimeResult { result } => result,
            other => panic!("unexpected prep message {other:?}"),
        })
        .collect()
}

fn owner_events(engine_rx: &mut EngineEventReceiver) -> Vec<EngineEvent> {
    std::iter::from_fn(|| engine_rx.try_recv().ok())
        .filter(|event| matches!(event, EngineEvent::SetPreparedInstrumentOwner { .. }))
        .collect()
}

#[test]
fn a_bundled_sample_loads_into_a_sampler_owner() {
    let (engine_tx, mut engine_rx) = event_queue();
    let (control, results) = spawn_desktop_audio_control(engine_tx);
    control
        .enqueue_instrument_slot(0, 7, sampler(KICK), ())
        .unwrap();

    assert!(matches!(
        settled_results(&control, &results).as_slice(),
        [RuntimeStoreResult::SamplesLoaded { instrument_slot: 0, paths }] if paths == &[KICK.to_string()]
    ));
    assert!(matches!(
        owner_events(&mut engine_rx).as_slice(),
        [EngineEvent::SetPreparedInstrumentOwner {
            generation: 7,
            sample_bank: Some(bank),
            ..
        }] if bank.slots[0].buffer.is_some()
    ));
}

#[test]
fn a_preview_outside_the_sample_roots_reports_not_found_without_an_audio_event() {
    let (engine_tx, mut engine_rx) = event_queue();
    let (control, results) = spawn_desktop_audio_control(engine_tx);
    control
        .enqueue_sample_preview(0, "../missing.wav".into(), 96, ())
        .unwrap();

    assert!(matches!(
        settled_results(&control, &results).as_slice(),
        [RuntimeStoreResult::RuntimeFailure { error }]
            if error.domain == RuntimeErrorDomain::Sample
                && error.operation == RuntimeOperation::SamplePreview
                && error.code == RuntimeErrorCode::NotFound
    ));
    assert!(engine_rx.try_recv().is_err());
}

#[test]
fn a_full_engine_queue_fails_the_owner_without_activating_it() {
    let (engine_tx, mut engine_rx) = event_queue();
    for epoch in 0..64 {
        engine_tx
            .send(EngineEvent::MomentaryFxStop { epoch })
            .unwrap();
    }
    let (control, results) = spawn_desktop_audio_control(engine_tx);
    control
        .enqueue_instrument_slot(0, 7, sampler(KICK), ())
        .unwrap();

    assert!(matches!(
        settled_results(&control, &results).as_slice(),
        [RuntimeStoreResult::RuntimeFailure { error }]
            if error.code == RuntimeErrorCode::OperationFailed
                && error.operation == RuntimeOperation::AudioCommand
    ));
    assert!(owner_events(&mut engine_rx).is_empty());
}
