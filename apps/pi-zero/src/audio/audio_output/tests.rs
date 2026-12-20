#[cfg(board_orange)]
use media_recording::RecorderService;

#[test]
fn scheduler_labels_preserve_sink_identity() {
    assert_eq!(super::AudioSink::Jack.scheduler_label(), "Jack");
    assert_eq!(super::AudioSink::Usb.scheduler_label(), "USB");
}

#[cfg(board_not_orange)]
#[test]
fn raspberry_cpal_errors_preserve_route_classification() {
    assert_eq!(
        super::cpal_audio_output::map_default_config_error(
            cpal::DefaultStreamConfigError::DeviceNotAvailable
        ),
        crate::audio_route::RouteOpenError::Disconnected
    );
    assert_eq!(
        super::cpal_audio_output::map_default_config_error(
            cpal::DefaultStreamConfigError::DeviceBusy
        ),
        crate::audio_route::RouteOpenError::Busy
    );
    assert!(matches!(
        super::cpal_audio_output::map_default_config_error(
            cpal::DefaultStreamConfigError::StreamTypeNotSupported
        ),
        crate::audio_route::RouteOpenError::Unsupported(_)
    ));
    assert_eq!(
        super::cpal_audio_output::map_build_stream_error(cpal::BuildStreamError::DeviceBusy),
        crate::audio_route::RouteOpenError::Busy
    );
    assert_eq!(
        super::cpal_audio_output::map_play_stream_error(cpal::PlayStreamError::DeviceNotAvailable),
        crate::audio_route::RouteOpenError::Disconnected
    );
}

#[test]
fn audio_manager_rejects_missing_jack_before_device_access() {
    let outputs = playback_runtime::AudioOutputSet::from_flags(false, true, false).unwrap();
    match super::AudioManager::new(playback_runtime::AudioOptimization::Latency, outputs) {
        Err(error) => assert_eq!(error, "Jack Audio is always on"),
        Ok(_) => panic!("missing Jack should be rejected"),
    }
}

#[cfg(board_not_orange)]
#[test]
fn raspberry_dsp_profiles_select_the_authoritative_audio_geometry() {
    let latency = super::audio_profile::AudioProfile::from_optimization(
        playback_runtime::AudioOptimization::Latency,
    );
    assert_eq!(latency.output_buffer_frames, 256);
    assert_eq!(latency.expected_alsa_period_frames, 64);
    assert_eq!(latency.internal_block_frames, 128);
    assert_eq!(latency.lookahead_frames, 0);
    assert_eq!(
        latency.voice_limits,
        realtime_engine::synth::VoiceLimits {
            cap: 64,
            soft_start: 0.76,
            balanced_start: 0.70,
            hard_start: 0.62,
        }
    );

    let capacity = super::audio_profile::AudioProfile::from_optimization(
        playback_runtime::AudioOptimization::Capacity,
    );
    assert_eq!(capacity.output_buffer_frames, 256);
    assert_eq!(capacity.expected_alsa_period_frames, 64);
    assert_eq!(capacity.internal_block_frames, 256);
    assert_eq!(capacity.lookahead_frames, 256);
    assert_eq!(
        capacity.voice_limits,
        realtime_engine::synth::VoiceLimits {
            cap: 80,
            soft_start: 0.70,
            balanced_start: 0.64,
            hard_start: 0.56,
        }
    );
}

#[cfg(board_orange)]
#[test]
fn orange_dsp_profiles_select_the_authoritative_audio_geometry() {
    let latency = super::audio_profile::AudioProfile::from_optimization(
        playback_runtime::AudioOptimization::Latency,
    );
    assert_eq!(latency.output_buffer_frames, 128);
    assert_eq!(latency.expected_alsa_period_frames, 32);
    assert_eq!(latency.internal_block_frames, 32);
    assert_eq!(latency.lookahead_frames, 0);
    assert_eq!(
        latency.voice_limits,
        realtime_engine::synth::VoiceLimits {
            cap: 96,
            soft_start: 0.86,
            balanced_start: 0.80,
            hard_start: 0.72,
        }
    );

    let capacity = super::audio_profile::AudioProfile::from_optimization(
        playback_runtime::AudioOptimization::Capacity,
    );
    assert_eq!(capacity.output_buffer_frames, 256);
    assert_eq!(capacity.expected_alsa_period_frames, 64);
    assert_eq!(capacity.internal_block_frames, 128);
    assert_eq!(capacity.lookahead_frames, 128);
    assert_eq!(
        capacity.voice_limits,
        realtime_engine::synth::VoiceLimits {
            cap: 128,
            soft_start: 0.70,
            balanced_start: 0.64,
            hard_start: 0.56,
        }
    );
}

#[cfg(board_orange)]
#[test]
fn orange_render_quantum_uses_the_capability_default() {
    assert_eq!(
        rodio_engine_source::EngineSource::resolve_block_frames(
            realtime_engine::synth::DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES
        ),
        128
    );
}

#[cfg(board_orange)]
#[test]
fn orange_multiple_routes_record_samples_once_from_the_selected_owner() {
    let outputs = playback_runtime::AudioOutputSet::from_flags(true, true, true).unwrap();
    let owner = crate::audio_recording::recording_owner(outputs).unwrap();
    let directory = crate::test_temp_dir::unique_temp_path("octessera-orange-recording-owner");
    let mut recorder = RecorderService::new(directory.clone());
    let tap = recorder.start_audio(1).unwrap();

    for sink in super::AudioSink::selected(outputs) {
        if owner == sink {
            let mut chunk = tap.new_chunk();
            assert!(chunk.push_frame(0, i16::MAX));
            assert!(chunk.push_frame(i16::MIN, -1));
            tap.push_chunk(chunk);
        }
    }
    let outcome = recorder.stop_audio().unwrap().unwrap();
    assert_eq!(outcome.frames_written, 2);

    let path = std::fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().and_then(|extension| extension.to_str()) == Some("wav"))
        .unwrap();
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 8);
    let _ = std::fs::remove_dir_all(directory);
}
