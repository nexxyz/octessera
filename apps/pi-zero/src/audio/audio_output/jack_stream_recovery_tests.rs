use super::audio_output_open::{jack_stream_health, JackStreamOpener, OpenedAudioSink};
use super::audio_profile::AudioProfile;
use super::jack_stream_recovery::JackRecoveryController;
use super::{AudioManager, AudioOpenPolicy, AudioSink};
use crate::audio_engine_owner::AudioEngineOwner;
use crate::audio_replay::ReplayCache;
use crate::audio_route::AudioRouteStatus;
use crate::audio_stream_health::{AudioStreamHealth, AudioStreamStatus};
use realtime_engine::synth::SourceWorkerHealth;
use rodio_engine_source::event_queue;
use std::sync::{Arc, Mutex};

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
    let mut jack_controller =
        JackRecoveryController::new(opened(jack_tx, jack_health.clone()), jack_engine.clone())
            .unwrap();

    jack_health.mark_worker_health(SourceWorkerHealth::DeadlineMiss);
    assert!(!jack_controller.detach_if_lost());

    assert_eq!(jack_controller.device_status(), AudioStreamStatus::Healthy);
    assert_eq!(jack_controller.runtime_status(), AudioStreamStatus::Healthy);
    assert_eq!(jack_health.external_status(), AudioStreamStatus::Healthy);
    assert_eq!(jack_health.runtime_status(), AudioStreamStatus::Healthy);
    assert_eq!(jack_health.worker_health(), SourceWorkerHealth::Healthy);
    assert!(jack_engine.is_attached());

    jack_health.mark_worker_health(SourceWorkerHealth::CompletionFailed);
    assert!(!jack_controller.detach_if_lost());

    assert_eq!(
        jack_controller.runtime_status(),
        AudioStreamStatus::Terminal
    );
    assert!(jack_engine.is_attached());
}

/// A lost Jack stream detaches the playing engine, whose sound, a sample preview's included, ends
/// there: the step that lets go of it says so once, and the stream stays down.
#[test]
fn a_lost_jack_stream_lets_go_of_the_engine_once_and_turns_terminal() {
    let (engine_tx, _engine_rx) = event_queue();
    let engine = AudioEngineOwner::new(ReplayCache::default());
    let health = jack_stream_health();
    let mut controller =
        JackRecoveryController::new(opened(engine_tx, health.clone()), engine.clone()).unwrap();
    assert!(!controller.detach_if_lost());

    health.log(cpal::StreamError::DeviceNotAvailable);
    assert!(controller.detach_if_lost());
    assert!(!engine.is_attached());
    assert!(!controller.detach_if_lost());

    assert_eq!(controller.device_status(), AudioStreamStatus::Terminal);
    assert_eq!(controller.runtime_status(), AudioStreamStatus::Terminal);
}

/// The board loops' view of a lost Jack stream: the manager lets go of the engine once, marks the
/// Jack route faulted and reports the terminal status that ends in the fault screen.
#[test]
fn audio_manager_reports_a_lost_jack_stream_as_terminal() {
    let health = jack_stream_health();
    let mut manager = AudioManager::with_test_jack(health.clone());
    assert!(!manager.detach_audio_if_lost());
    assert_eq!(
        manager.required_jack_runtime_status(),
        AudioStreamStatus::Healthy
    );

    health.log(cpal::StreamError::DeviceNotAvailable);

    assert!(manager.detach_audio_if_lost());
    assert!(!manager.detach_audio_if_lost());
    assert_eq!(
        manager.required_jack_runtime_status(),
        AudioStreamStatus::Terminal
    );
    assert_eq!(
        crate::audio_route::status(&manager.route_registry, AudioSink::Jack),
        AudioRouteStatus::Faulted
    );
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
