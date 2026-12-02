use super::audio_output_open::OpenedAudioSink;
use super::audio_profile::OrangeAudioProfile;
use super::orange_audio_recovery::{
    OrangeRecoveryClock, OrangeRecoveryController, OrangeRecoveryDependencies, OrangeRecoveryOpener,
};
use super::AudioSink;
use crate::audio_engine_owner::AudioEngineOwner;
use crate::audio_replay::ReplayCache;
use crate::audio_route::RouteOpenError;
use crate::audio_stream_health::{AudioStreamHealth, AudioStreamStatus};
use realtime_engine::synth::{
    default_synth_config, prepare_instrument_slot_config, InstrumentSlotConfig, SampleBankConfig,
    SampleBankParamId, SourceWorkerHealth,
};
use rodio_engine_source::{event_queue, EngineEvent, EngineEventReceiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn opener_with_calls() -> (OrangeRecoveryOpener, Arc<Mutex<usize>>) {
    let calls = Arc::new(Mutex::new(0));
    let call_count = calls.clone();
    let opener: OrangeRecoveryOpener = Arc::new(move |_, _, _, _, _, _, _| {
        *call_count.lock().unwrap() += 1;
        Err(RouteOpenError::Fault(
            "unexpected recovery opener call".into(),
        ))
    });
    (opener, calls)
}

fn clock() -> OrangeRecoveryClock {
    Arc::new(Instant::now)
}

fn opened(
    engine_tx: rodio_engine_source::EngineEventSender,
    health: AudioStreamHealth,
) -> OpenedAudioSink {
    OpenedAudioSink {
        engine_tx: Some(engine_tx),
        _stream: None,
        health,
        _test_engine_rx: None,
    }
}

#[test]
fn worker_terminal_stays_separate_from_orange_route_recovery() {
    let (jack_tx, _jack_rx) = event_queue();
    let jack_engine = AudioEngineOwner::new(ReplayCache::default());
    let jack_health = AudioStreamHealth::new("Jack".into());
    let (jack_opener, jack_calls) = opener_with_calls();
    let mut jack_controller = OrangeRecoveryController::new_initial_with_dependencies(
        AudioSink::Jack,
        opened(jack_tx, jack_health.clone()),
        OrangeRecoveryDependencies {
            profile: OrangeAudioProfile::from_optimization(
                playback_runtime::AudioOptimization::Capacity,
            ),
            engine: jack_engine.clone(),
            mix_taps: None,
            mirror_producers: [None, None],
            opener: jack_opener,
            clock: clock(),
        },
    )
    .unwrap();

    jack_health.mark_worker_health(SourceWorkerHealth::DeadlineMiss);
    assert!(!jack_controller.recover_if_due());

    assert_eq!(*jack_calls.lock().unwrap(), 0);
    assert_eq!(jack_controller.device_status(), AudioStreamStatus::Healthy);
    assert_eq!(jack_controller.runtime_status(), AudioStreamStatus::Healthy);
    assert_eq!(jack_health.external_status(), AudioStreamStatus::Healthy);
    assert_eq!(jack_health.runtime_status(), AudioStreamStatus::Healthy);
    assert_eq!(jack_health.worker_health(), SourceWorkerHealth::Healthy);
    assert!(jack_engine.is_attached());

    jack_health.mark_worker_health(SourceWorkerHealth::CompletionFailed);
    assert!(!jack_controller.recover_if_due());

    assert_eq!(*jack_calls.lock().unwrap(), 0);
    assert_eq!(
        jack_controller.runtime_status(),
        AudioStreamStatus::Terminal
    );
    assert!(jack_engine.is_attached());
}
/// A lost DAC detaches the playing engine, whose sound, a sample preview's included, ends there:
/// the step that lets go of it says so once, and the retries after it do not.
#[test]
fn letting_go_of_the_playing_engine_is_reported_once() {
    let (engine_tx, _engine_rx) = event_queue();
    let engine = AudioEngineOwner::new(ReplayCache::default());
    let health = AudioStreamHealth::optional("Jack".into());
    let (opener, _calls) = opener_with_calls();
    let mut controller = OrangeRecoveryController::new_initial_with_dependencies(
        AudioSink::Jack,
        opened(engine_tx, health.clone()),
        OrangeRecoveryDependencies {
            profile: OrangeAudioProfile::from_optimization(
                playback_runtime::AudioOptimization::Capacity,
            ),
            engine: engine.clone(),
            mix_taps: None,
            mirror_producers: [None, None],
            opener,
            clock: clock(),
        },
    )
    .unwrap();
    assert!(!controller.recover_if_due());

    health.log(cpal::StreamError::DeviceNotAvailable);
    assert!(controller.recover_if_due());
    assert!(!engine.is_attached());
    assert!(!controller.recover_if_due());
}

#[test]
fn jack_reopen_drains_stale_load_status_before_passing_fresh_sender() {
    let (load_tx, load_rx) = rodio_engine_source::audio_load_status_channel();
    load_tx.try_send(load_status(0.95));
    let health = AudioStreamHealth::optional("Jack".into());
    let (initial_tx, _initial_rx) = event_queue();
    let initial = opened(initial_tx, health.clone());
    let seen_sender = Arc::new(Mutex::new(false));
    let seen_sender_for_opener = seen_sender.clone();
    let opener: OrangeRecoveryOpener = Arc::new(move |_, _sink, health, _, sender, _, _| {
        *seen_sender_for_opener.lock().unwrap() = sender.is_some();
        sender.unwrap().try_send(load_status(0.7));
        let (engine_tx, engine_rx) = event_queue();
        Ok(OpenedAudioSink {
            engine_tx: Some(engine_tx),
            _stream: None,
            health,
            _test_engine_rx: Some(Arc::new(Mutex::new(engine_rx))),
        })
    });
    let clock = clock();
    let mut controller = OrangeRecoveryController::new_initial_with_dependencies(
        AudioSink::Jack,
        initial,
        OrangeRecoveryDependencies {
            profile: OrangeAudioProfile::from_optimization(
                playback_runtime::AudioOptimization::Capacity,
            ),
            engine: AudioEngineOwner::new(ReplayCache::default()),
            mix_taps: None,
            mirror_producers: [None, None],
            opener,
            clock,
        },
    )
    .unwrap();
    health.log(cpal::StreamError::DeviceNotAvailable);
    controller.recover_if_due();
    controller.recover_if_due_with(|| while load_rx.try_recv().is_ok() {}, Some(load_tx));

    assert!(*seen_sender.lock().unwrap());
    assert_eq!(load_rx.try_recv().unwrap().worker_utilization, Some(0.7));
}

#[test]
fn required_recovery_replays_preserved_sample_bank_before_synth_owner() {
    let (initial_tx, _initial_rx) = event_queue();
    let health = AudioStreamHealth::optional("Jack".into());
    let config = prepare_instrument_slot_config(InstrumentSlotConfig {
        fm: None,
        pluck: None,
        drum: None,
        kind: "synth".into(),
        synth: default_synth_config(),
        mixer: None,
    });
    let mut replay = ReplayCache::default();
    replay.remember(&EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 1,
        config: config.clone(),
        sample_bank: Some(SampleBankConfig {
            gain_pct: 42.0,
            ..Default::default()
        }),
    });
    replay.remember(&EngineEvent::SetSampleBankParam {
        instrument_slot: 0,
        generation: 1,
        param: SampleBankParamId::TuneSemis,
        value: 3.0,
    });
    replay.remember(&EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 2,
        config,
        sample_bank: None,
    });
    let recovered_receiver = Arc::new(Mutex::new(None::<Arc<Mutex<EngineEventReceiver>>>));
    let receiver_for_opener = recovered_receiver.clone();
    let opener: OrangeRecoveryOpener = Arc::new(move |_, _, health, _, _, _, _| {
        let (engine_tx, engine_rx) = event_queue();
        *receiver_for_opener.lock().unwrap() = Some(Arc::new(Mutex::new(engine_rx)));
        Ok(OpenedAudioSink {
            engine_tx: Some(engine_tx),
            _stream: None,
            health,
            _test_engine_rx: None,
        })
    });
    let now = Arc::new(Mutex::new(Instant::now()));
    let clock_now = now.clone();
    let clock: OrangeRecoveryClock = Arc::new(move || *clock_now.lock().unwrap());
    let initial = opened(initial_tx, health.clone());
    let mut controller = OrangeRecoveryController::new_initial_with_dependencies(
        AudioSink::Jack,
        initial,
        OrangeRecoveryDependencies {
            profile: OrangeAudioProfile::from_optimization(
                playback_runtime::AudioOptimization::Capacity,
            ),
            engine: AudioEngineOwner::new(replay),
            mix_taps: None,
            mirror_producers: [None, None],
            opener,
            clock,
        },
    )
    .unwrap();

    health.log(cpal::StreamError::DeviceNotAvailable);
    controller.recover_if_due();
    controller.recover_if_due();
    *now.lock().unwrap() += Duration::from_millis(250);
    controller.recover_if_due();

    let receiver = recovered_receiver.lock().unwrap().take().unwrap();
    let mut receiver = receiver.lock().unwrap();
    let mut events = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        events.push(event);
    }
    let bank_index = events
        .iter()
        .position(|event| {
            matches!(
                event,
                EngineEvent::SetPreparedSampleBank {
                    generation: 1,
                    bank,
                    ..
                } if bank.gain_pct == 42.0
            )
        })
        .unwrap();
    let owner_index = events
        .iter()
        .position(|event| {
            matches!(
                event,
                EngineEvent::SetPreparedInstrumentOwner {
                    generation: 2,
                    sample_bank: None,
                    ..
                }
            )
        })
        .unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, EngineEvent::SetPreparedSampleBank { .. }))
            .count(),
        1
    );
    assert!(bank_index < owner_index);
}

fn load_status(worker_utilization: f32) -> realtime_engine::synth::AudioLoadStatus {
    realtime_engine::synth::AudioLoadStatus {
        ratio: 0.2,
        worker_utilization: Some(worker_utilization),
        missed_quantum_flash: false,
        output_clipped: false,
        block_ratio_p95: 0.2,
        block_ratio_max: 0.2,
        blocks: 1,
        control_events: 0,
        config_events: 0,
        rendered_quantums: 0,
        repeated_quantums: 0,
        dropped_quantums: 0,
        deadline_misses: 0,
        deadline_recoveries: 0,
        peak: realtime_engine::synth::BlockPeak::default(),
    }
}
