use super::audio_output_open::OpenedAudioSink;
use super::audio_profile::AudioProfile;
use super::{AudioManager, AudioOpenPolicy};
use crate::audio_route::new_registry;
use crate::audio_stream_health::AudioStreamHealth;
use crate::host_adapter::PiHostAdapter;
use playback_runtime::{
    HostMessage, NativeRunner, NativeRunnerConfig, PlaybackRuntime, RunnerMessage, RuntimeConfig,
    RuntimePlatformEffect, SyncSource,
};
use realtime_engine::synth::{AudioLoadStatus, AutoStartLoads};
use rodio_engine_source::{event_queue, AudioLoadStatusSender, EngineEvent, EngineSource};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[test]
fn orange_jack_status_reaches_the_runtime_snapshot_and_oled() {
    let outputs = playback_runtime::AudioOutputSet::jack();
    let mut manager = AudioManager::new_with_opener(
        AudioProfile::from_optimization(playback_runtime::AudioOptimization::Capacity),
        AudioOpenPolicy::Outputs(outputs),
        load_tx_capturing_opener,
        new_registry(outputs),
    )
    .unwrap();
    let load_tx = OPENED_JACK_LOAD_TX.take();
    let (mut playback, mut runner, mut host, root) = runtime_with_snapshot(manager.service());

    let (source_tx, source_rx) = event_queue();
    let (mut source, shutdown) = EngineSource::with_routing_tree_persistent_workers(
        source_rx,
        48_000,
        128,
        load_tx,
        AutoStartLoads::RASPBERRY_LATENCY,
    )
    .unwrap();
    source_tx
        .send(EngineEvent::NoteOn {
            instrument_slot: 0,
            note: 60,
            velocity: 100,
            duration_ms: 1_000,
            at: None,
        })
        .unwrap();
    let status_deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while Instant::now() < status_deadline
        && !playback
            .last_snapshot()
            .and_then(|snapshot| snapshot["workerUtilization"].as_f64())
            .is_some_and(|value| value.is_finite())
    {
        for _ in 0..256 {
            source.next();
        }
        let output = manager.drain_audio_load_status(&mut playback);
        crate::orange_runtime::process_runtime_output(
            &mut playback,
            &mut runner,
            &mut host,
            output,
        )
        .unwrap();
    }
    drop(source);
    assert_eq!(shutdown.shutdown().joined_workers, 2);
    let output = manager.drain_audio_load_status(&mut playback);
    crate::orange_runtime::process_runtime_output(&mut playback, &mut runner, &mut host, output)
        .unwrap();

    let snapshot = playback.last_snapshot().expect("runtime snapshot");
    assert!(snapshot["workerUtilization"].as_f64().unwrap().is_finite());
    assert!(playback.last_oled_frame().is_some());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn orange_status_drain_keeps_newest_and_absent_evidence_stays_hidden() {
    let outputs = playback_runtime::AudioOutputSet::jack();
    let mut manager = AudioManager::new_with_opener(
        AudioProfile::from_optimization(playback_runtime::AudioOptimization::Capacity),
        AudioOpenPolicy::Outputs(outputs),
        load_tx_capturing_opener,
        new_registry(outputs),
    )
    .unwrap();
    let load_tx = OPENED_JACK_LOAD_TX.take().unwrap();
    let (mut playback, mut runner, mut host, root) = runtime_with_snapshot(manager.service());

    load_tx.try_send(status(Some(0.8), true));
    load_tx.try_send(status(Some(0.9), true));
    let output = manager.drain_audio_load_status(&mut playback);
    crate::orange_runtime::process_runtime_output(&mut playback, &mut runner, &mut host, output)
        .unwrap();
    assert!(
        (playback.last_snapshot().unwrap()["workerUtilization"]
            .as_f64()
            .unwrap()
            - 0.9)
            .abs()
            < 1e-6
    );
    assert_eq!(
        playback.last_snapshot().unwrap()["missedQuantumFlash"],
        true
    );

    load_tx.try_send(status(None, false));
    let output = manager.drain_audio_load_status(&mut playback);
    crate::orange_runtime::process_runtime_output(&mut playback, &mut runner, &mut host, output)
        .unwrap();
    let snapshot = playback.last_snapshot().unwrap();
    assert!(!snapshot
        .as_object()
        .unwrap()
        .contains_key("workerUtilization"));
    assert_eq!(snapshot["missedQuantumFlash"], false);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn orange_latency_jack_clipping_reaches_the_runtime() {
    let outputs = playback_runtime::AudioOutputSet::jack();
    let mut manager = AudioManager::new_with_opener(
        super::direct_cpal_tests::latency_config(),
        AudioOpenPolicy::Outputs(outputs),
        load_tx_capturing_opener,
        new_registry(outputs),
    )
    .unwrap();
    let (mut playback, mut runner, mut host, root) = runtime_with_snapshot(manager.service());
    let jack_load_tx = OPENED_JACK_LOAD_TX.take();
    assert!(
        jack_load_tx.is_some(),
        "Latency manager opened Jack without a load-status sender"
    );

    super::direct_cpal_tests::play_clipping_latency_jack_source(jack_load_tx);
    let output = manager.drain_audio_load_status(&mut playback);
    crate::orange_runtime::process_runtime_output(&mut playback, &mut runner, &mut host, output)
        .unwrap();

    let (metrics, _) = playback.native_presentation_state();
    assert!(metrics.output_clipping, "CLIP did not reach the runtime");
    assert_eq!(metrics.worker_utilization, None);
    assert!(!metrics.missed_quantum_flash);
    let _ = std::fs::remove_dir_all(root);
}

fn status(worker_utilization: Option<f32>, missed_quantum_flash: bool) -> AudioLoadStatus {
    AudioLoadStatus {
        ratio: 0.2,
        worker_utilization,
        missed_quantum_flash,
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
        sounding_voices: 0,
        voice_budget: 0,
        audio_misses: 0,
        audio_miss_epoch: 0,
    }
}

fn runtime_with_snapshot(
    audio: super::super::AudioService,
) -> (PlaybackRuntime, NativeRunner, PiHostAdapter, PathBuf) {
    let root = crate::test_temp_dir::unique_temp_path("octessera-orange-audio-status");
    let mut playback = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    let mut host = PiHostAdapter::with_directories(
        audio,
        root.join("store"),
        root.join("samples"),
        Arc::new(|_| {}),
        false,
    )
    .unwrap();
    let output = playback
        .dispatch_runner_messages(
            vec![RunnerMessage::PlatformEffects {
                effects: vec![
                    RuntimePlatformEffect::StoreLoadDefault,
                    RuntimePlatformEffect::MidiListOutputsRequest,
                    RuntimePlatformEffect::MidiListInputsRequest,
                ],
            }],
            &mut runner,
            &mut host,
        )
        .unwrap();
    crate::orange_runtime::process_runtime_output(&mut playback, &mut runner, &mut host, output)
        .unwrap();
    crate::runtime_dispatch::dispatch(
        &mut playback,
        &mut runner,
        &mut host,
        HostMessage::TransportPulseStep {
            pulses: 0,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(true),
        },
    )
    .unwrap();
    (playback, runner, host, root)
}

fn test_opener(
    _profile: AudioProfile,
    health: AudioStreamHealth,
    _recording_tap: Option<super::MixTapState>,
    _load_tx: Option<AudioLoadStatusSender>,
    _mirror_producers: rodio_engine_source::PcmMirrorProducers,
) -> Result<OpenedAudioSink, crate::audio_route::RouteOpenError> {
    let (engine_tx, engine_rx) = event_queue();
    Ok(OpenedAudioSink {
        engine_tx: Some(engine_tx),
        _stream: None,
        health,
        _test_engine_rx: Some(Arc::new(std::sync::Mutex::new(engine_rx))),
    })
}

thread_local! {
    static OPENED_JACK_LOAD_TX: std::cell::Cell<Option<AudioLoadStatusSender>> =
        const { std::cell::Cell::new(None) };
}

fn load_tx_capturing_opener(
    profile: AudioProfile,
    health: AudioStreamHealth,
    recording_tap: Option<super::MixTapState>,
    load_tx: Option<AudioLoadStatusSender>,
    mirror_producers: rodio_engine_source::PcmMirrorProducers,
) -> Result<OpenedAudioSink, crate::audio_route::RouteOpenError> {
    OPENED_JACK_LOAD_TX.set(load_tx.clone());
    test_opener(profile, health, recording_tap, load_tx, mirror_producers)
}
