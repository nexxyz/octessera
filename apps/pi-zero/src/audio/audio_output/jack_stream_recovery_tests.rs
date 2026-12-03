use super::audio_output_open::{jack_stream_health, JackStreamOpener, OpenedAudioSink};
use super::audio_profile::AudioProfile;
use super::jack_stream_recovery::{
    JackRecoveryClock, JackRecoveryController, JackRecoveryDependencies, JACK_RECOVERY_MAX_ATTEMPTS,
};
use super::{AudioManager, AudioOpenPolicy, AudioSink};
use crate::audio_engine_owner::AudioEngineOwner;
use crate::audio_replay::ReplayCache;
use crate::audio_route::{AudioRouteStatus, RouteOpenError};
use crate::audio_stream_health::{AudioStreamHealth, AudioStreamStatus};
use realtime_engine::synth::{
    default_synth_config, prepare_instrument_slot_config, InstrumentSlotConfig, SampleBankConfig,
    SampleBankParamId, SourceWorkerHealth,
};
use rodio_engine_source::{event_queue, EngineEvent, EngineEventReceiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn opener_with_calls(error: RouteOpenError) -> (JackStreamOpener, Arc<Mutex<usize>>) {
    let calls = Arc::new(Mutex::new(0));
    let call_count = calls.clone();
    let opener: JackStreamOpener = Arc::new(move |_, _, _, _, _| {
        *call_count.lock().unwrap() += 1;
        Err(error.clone())
    });
    (opener, calls)
}

fn unexpected_opener() -> (JackStreamOpener, Arc<Mutex<usize>>) {
    opener_with_calls(RouteOpenError::Fault(
        "unexpected recovery opener call".into(),
    ))
}

fn clock() -> JackRecoveryClock {
    Arc::new(Instant::now)
}

fn manual_clock() -> (JackRecoveryClock, Arc<Mutex<Instant>>) {
    let now = Arc::new(Mutex::new(Instant::now()));
    let clock_now = now.clone();
    (Arc::new(move || *clock_now.lock().unwrap()), now)
}

fn dependencies(
    engine: AudioEngineOwner,
    opener: JackStreamOpener,
    clock: JackRecoveryClock,
) -> JackRecoveryDependencies {
    JackRecoveryDependencies {
        profile: AudioProfile::from_optimization(playback_runtime::AudioOptimization::Capacity),
        engine,
        mix_taps: None,
        mirror_producers: [None, None],
        opener,
        clock,
    }
}

/// The health a recoverable loss needs: the reopen path below runs only for it, while the
/// production Jack health (`jack_stream_health`) turns every stream error terminal.
fn recoverable_jack_health() -> AudioStreamHealth {
    AudioStreamHealth::optional("Jack".into())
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
fn worker_terminal_stays_separate_from_jack_route_recovery() {
    let (jack_tx, _jack_rx) = event_queue();
    let jack_engine = AudioEngineOwner::new(ReplayCache::default());
    let jack_health = jack_stream_health();
    let (jack_opener, jack_calls) = unexpected_opener();
    let mut jack_controller = JackRecoveryController::new(
        opened(jack_tx, jack_health.clone()),
        dependencies(jack_engine.clone(), jack_opener, clock()),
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
/// A lost Jack stream detaches the playing engine, whose sound, a sample preview's included, ends
/// there: the step that lets go of it says so once, and the stream stays down without a reopen.
#[test]
fn a_lost_jack_stream_lets_go_of_the_engine_once_and_turns_terminal() {
    let (engine_tx, _engine_rx) = event_queue();
    let engine = AudioEngineOwner::new(ReplayCache::default());
    let health = jack_stream_health();
    let (opener, calls) = unexpected_opener();
    let mut controller = JackRecoveryController::new(
        opened(engine_tx, health.clone()),
        dependencies(engine.clone(), opener, clock()),
    )
    .unwrap();
    assert!(!controller.recover_if_due());

    health.log(cpal::StreamError::DeviceNotAvailable);
    assert!(controller.recover_if_due());
    assert!(!engine.is_attached());
    assert!(!controller.recover_if_due());

    assert_eq!(controller.device_status(), AudioStreamStatus::Terminal);
    assert_eq!(controller.runtime_status(), AudioStreamStatus::Terminal);
    assert_eq!(*calls.lock().unwrap(), 0);
}

#[test]
fn a_recoverable_loss_lets_go_of_the_engine_once_while_it_retries() {
    let (engine_tx, _engine_rx) = event_queue();
    let engine = AudioEngineOwner::new(ReplayCache::default());
    let health = recoverable_jack_health();
    let (opener, _calls) = opener_with_calls(RouteOpenError::Disconnected);
    let mut controller = JackRecoveryController::new(
        opened(engine_tx, health.clone()),
        dependencies(engine.clone(), opener, clock()),
    )
    .unwrap();

    health.log(cpal::StreamError::DeviceNotAvailable);
    assert!(controller.recover_if_due());
    assert!(!engine.is_attached());
    assert!(!controller.recover_if_due());
    assert_eq!(controller.device_status(), AudioStreamStatus::Recovering);
}

#[test]
fn a_recoverable_loss_turns_terminal_after_the_last_failed_reopen() {
    let (engine_tx, _engine_rx) = event_queue();
    let health = recoverable_jack_health();
    let (opener, calls) = opener_with_calls(RouteOpenError::Disconnected);
    let (clock, now) = manual_clock();
    let mut controller = JackRecoveryController::new(
        opened(engine_tx, health.clone()),
        dependencies(AudioEngineOwner::new(ReplayCache::default()), opener, clock),
    )
    .unwrap();

    health.log(cpal::StreamError::DeviceNotAvailable);
    controller.recover_if_due();
    for _ in 0..JACK_RECOVERY_MAX_ATTEMPTS {
        assert_eq!(controller.device_status(), AudioStreamStatus::Recovering);
        controller.recover_if_due();
        *now.lock().unwrap() += Duration::from_millis(50);
    }

    assert_eq!(*calls.lock().unwrap(), JACK_RECOVERY_MAX_ATTEMPTS);
    assert_eq!(controller.device_status(), AudioStreamStatus::Terminal);
    assert!(health.external_is_terminal());
}

#[test]
fn a_recoverable_loss_turns_terminal_at_once_when_the_reopen_faults() {
    let (engine_tx, _engine_rx) = event_queue();
    let health = recoverable_jack_health();
    let (opener, calls) = opener_with_calls(RouteOpenError::Busy);
    let mut controller = JackRecoveryController::new(
        opened(engine_tx, health.clone()),
        dependencies(
            AudioEngineOwner::new(ReplayCache::default()),
            opener,
            clock(),
        ),
    )
    .unwrap();

    health.log(cpal::StreamError::DeviceNotAvailable);
    controller.recover_if_due();
    controller.recover_if_due();

    assert_eq!(*calls.lock().unwrap(), 1);
    assert_eq!(controller.device_status(), AudioStreamStatus::Terminal);
}

/// The board loops' view of a lost Jack stream: the manager lets go of the engine once, marks the
/// Jack route faulted and reports the terminal status that ends in the fault screen.
#[test]
fn audio_manager_reports_a_lost_jack_stream_as_terminal() {
    let health = jack_stream_health();
    let mut manager = AudioManager::with_test_jack(health.clone());
    assert!(!manager.recover_audio_if_due());
    assert_eq!(
        manager.required_jack_runtime_status(),
        AudioStreamStatus::Healthy
    );

    health.log(cpal::StreamError::DeviceNotAvailable);

    assert!(manager.recover_audio_if_due());
    assert!(!manager.recover_audio_if_due());
    assert_eq!(
        manager.required_jack_runtime_status(),
        AudioStreamStatus::Terminal
    );
    assert_eq!(
        crate::audio_route::status(&manager.route_registry, AudioSink::Jack),
        AudioRouteStatus::Faulted
    );
}

#[test]
fn recoverable_loss_reopen_drains_stale_load_status_before_passing_fresh_sender() {
    let (load_tx, load_rx) = rodio_engine_source::audio_load_status_channel();
    load_tx.try_send(load_status(0.95));
    let health = recoverable_jack_health();
    let (initial_tx, _initial_rx) = event_queue();
    let initial = opened(initial_tx, health.clone());
    let seen_sender = Arc::new(Mutex::new(false));
    let seen_sender_for_opener = seen_sender.clone();
    let opener: JackStreamOpener = Arc::new(move |_, health, _, sender, _| {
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
    let mut controller = JackRecoveryController::new(
        initial,
        dependencies(
            AudioEngineOwner::new(ReplayCache::default()),
            opener,
            clock(),
        ),
    )
    .unwrap();
    health.log(cpal::StreamError::DeviceNotAvailable);
    controller.recover_if_due();
    controller.recover_if_due_with(|| while load_rx.try_recv().is_ok() {}, Some(load_tx));

    assert!(*seen_sender.lock().unwrap());
    assert_eq!(load_rx.try_recv().unwrap().worker_utilization, Some(0.7));
}

#[test]
fn recoverable_loss_reopen_replays_preserved_sample_bank_before_synth_owner() {
    let (initial_tx, _initial_rx) = event_queue();
    let health = recoverable_jack_health();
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
    let opener: JackStreamOpener = Arc::new(move |_, health, _, _, _| {
        let (engine_tx, engine_rx) = event_queue();
        *receiver_for_opener.lock().unwrap() = Some(Arc::new(Mutex::new(engine_rx)));
        Ok(OpenedAudioSink {
            engine_tx: Some(engine_tx),
            _stream: None,
            health,
            _test_engine_rx: None,
        })
    });
    let (clock, now) = manual_clock();
    let initial = opened(initial_tx, health.clone());
    let mut controller = JackRecoveryController::new(
        initial,
        dependencies(AudioEngineOwner::new(replay), opener, clock),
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

impl AudioManager {
    /// A Jack-only manager whose Jack stream reports through `health` and opens no hardware.
    pub(crate) fn with_test_jack(health: AudioStreamHealth) -> Self {
        let outputs = playback_runtime::AudioOutputSet::jack();
        let opener: JackStreamOpener = Arc::new(move |_, _, _, _, _| {
            let (engine_tx, engine_rx) = event_queue();
            Ok(OpenedAudioSink {
                engine_tx: Some(engine_tx),
                _stream: None,
                health: health.clone(),
                _test_engine_rx: Some(Arc::new(Mutex::new(engine_rx))),
            })
        });
        AudioManager::new_with_opener(
            AudioProfile::from_optimization(playback_runtime::AudioOptimization::Latency),
            AudioOpenPolicy::Outputs(outputs),
            opener,
            crate::audio_route::new_registry(outputs),
        )
        .unwrap()
    }
}
