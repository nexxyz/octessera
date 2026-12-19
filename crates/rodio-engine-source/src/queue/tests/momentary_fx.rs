use super::*;

#[test]
fn prepared_momentary_start_remains_structural() {
    let prepared = realtime_engine::synth::prepare_momentary_fx_start_with_epoch(
        "fx".into(),
        0,
        "stutter".into(),
        std::collections::BTreeMap::new(),
        MomentaryFxTarget::Global,
        44_100,
    )
    .unwrap();
    let (sender, mut receiver) = event_queue();
    sender
        .send(EngineEvent::PreparedMomentaryFxStart { config: prepared })
        .unwrap();
    assert_eq!(
        receiver.try_recv_classified().unwrap().0,
        QueueEventClass::StructuralRetiring
    );
}

#[test]
fn accepted_momentary_start_is_idempotent() {
    let prepared = prepare_momentary_fx_start_with_epoch(
        "fx".into(),
        1,
        "stutter".into(),
        std::collections::BTreeMap::new(),
        MomentaryFxTarget::Global,
        44_100,
    )
    .unwrap();
    let (sender, mut receiver) = event_queue();
    sender
        .send(EngineEvent::PreparedMomentaryFxStart {
            config: prepared.clone(),
        })
        .unwrap();
    sender
        .send(EngineEvent::PreparedMomentaryFxStart { config: prepared })
        .unwrap();

    assert!(matches!(
        receiver.try_recv(),
        Ok(EngineEvent::PreparedMomentaryFxStart { config }) if config.epoch() == 1
    ));
    assert!(matches!(
        receiver.try_recv(),
        Err(crossbeam_channel::TryRecvError::Empty)
    ));
}

#[test]
fn failed_momentary_start_enqueue_rolls_back_reservation() {
    let (sender, mut receiver) = event_queue();
    for _ in 0..STRUCTURAL_QUEUE_CAPACITY {
        sender
            .send(EngineEvent::SetPreparedInstruments {
                generation: 0,
                config: empty_prepared(),
            })
            .unwrap();
    }
    let start = prepare_momentary_fx_start_with_epoch(
        "fx".into(),
        41,
        "stutter".into(),
        std::collections::BTreeMap::new(),
        MomentaryFxTarget::Global,
        44_100,
    )
    .unwrap();
    assert_eq!(
        sender
            .send(EngineEvent::PreparedMomentaryFxStart { config: start })
            .unwrap_err(),
        QueueSendError::Full {
            queue: QueueKind::Structural
        }
    );
    assert!(matches!(
        sender
            .send(EngineEvent::MomentaryFxUpdate(
                realtime_engine::synth::prepare_momentary_fx_update(
                    41,
                    "stutter".into(),
                    std::collections::BTreeMap::new(),
                    44_100,
                )
                .unwrap(),
            ))
            .unwrap_err(),
        QueueSendError::Full { .. }
    ));

    receiver.try_recv().unwrap();
    let start = prepare_momentary_fx_start_with_epoch(
        "fx".into(),
        41,
        "stutter".into(),
        std::collections::BTreeMap::new(),
        MomentaryFxTarget::Global,
        44_100,
    )
    .unwrap();
    sender
        .send(EngineEvent::PreparedMomentaryFxStart { config: start })
        .unwrap();
    assert!(sender
        .send(EngineEvent::MomentaryFxUpdate(
            realtime_engine::synth::prepare_momentary_fx_update(
                41,
                "stutter".into(),
                std::collections::BTreeMap::new(),
                44_100,
            )
            .unwrap(),
        ))
        .is_ok());
}

#[test]
fn failed_momentary_stop_enqueue_keeps_reservation() {
    let (sender, mut receiver) = event_queue();
    sender
        .send(EngineEvent::PreparedMomentaryFxStart {
            config: prepare_momentary_fx_start_with_epoch(
                "fx".into(),
                42,
                "stutter".into(),
                std::collections::BTreeMap::new(),
                MomentaryFxTarget::Global,
                44_100,
            )
            .unwrap(),
        })
        .unwrap();
    for _ in 1..STRUCTURAL_QUEUE_CAPACITY {
        sender
            .send(EngineEvent::SetPreparedInstruments {
                generation: 0,
                config: empty_prepared(),
            })
            .unwrap();
    }
    assert_eq!(
        sender
            .send(EngineEvent::MomentaryFxStop { epoch: 42 })
            .unwrap_err(),
        QueueSendError::Full {
            queue: QueueKind::Structural
        }
    );
    assert!(sender
        .send(EngineEvent::MomentaryFxUpdate(
            realtime_engine::synth::prepare_momentary_fx_update(
                42,
                "stutter".into(),
                std::collections::BTreeMap::new(),
                44_100,
            )
            .unwrap(),
        ))
        .is_ok());

    receiver.try_recv().unwrap();
    sender
        .send(EngineEvent::MomentaryFxStop { epoch: 42 })
        .unwrap();
    assert!(sender
        .send(EngineEvent::MomentaryFxUpdate(
            realtime_engine::synth::prepare_momentary_fx_update(
                42,
                "stutter".into(),
                std::collections::BTreeMap::new(),
                44_100,
            )
            .unwrap(),
        ))
        .is_err());
}
