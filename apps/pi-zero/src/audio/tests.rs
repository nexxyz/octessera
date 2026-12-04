use super::*;
use std::sync::mpsc::Sender;

#[cfg(all(test, board_orange))]
pub(crate) fn test_service() -> (AudioService, AudioControlReceiver, EngineEventReceiver) {
    let (service, control_rx, event_rx, _) = test_service_with_prep_sender();
    (service, control_rx, event_rx)
}

#[cfg(test)]
pub(crate) fn test_service_for_sample_prep() -> AudioService {
    test_service_with_prep_result_sender().0
}

#[cfg(test)]
pub(crate) fn test_service_with_prep_result_sender() -> (AudioService, Sender<HostMessage>) {
    let (prep, _control_rx) = playback_runtime::audio_prep::audio_prep_channel();
    let (prep_result_tx, prep_result_rx) = std::sync::mpsc::channel();
    let service = AudioService {
        engine: crate::audio_engine_owner::AudioEngineOwner::new(),
        prep,
        sample_cache: rodio_engine_source::SampleDecodeCache::new(),
        #[cfg(board_not_orange)]
        route_registry: crate::audio_route::new_registry(AudioOutputSet::jack()),
        selected_outputs: crate::audio_route::SelectedOutputs::new(AudioOutputSet::jack()),
        prep_result_rx: Arc::new(Mutex::new(prep_result_rx)),
        recorder: Arc::new(Mutex::new(crate::audio_recording::recording_session(
            std::env::temp_dir().join("octessera-sample-prep-recordings"),
            std::env::temp_dir().join("octessera-sample-prep-screen-recordings"),
        ))),
        mix_taps: Arc::new(RwLock::new(super::audio_output::MixTaps::default())),
        recording_oled: Arc::new(RwLock::new(None)),
        accepted_oled_frame: Arc::new(RwLock::new(None)),
        accepted_leds: Arc::new(RwLock::new(None)),
    };
    (service, prep_result_tx)
}

#[cfg(all(test, board_not_orange))]
pub(crate) fn test_service_with_prep_worker() -> AudioService {
    let (prep, control_rx) = playback_runtime::audio_prep::audio_prep_channel();
    let (prep_result_tx, prep_result_rx) = std::sync::mpsc::channel();
    let service = AudioService {
        engine: crate::audio_engine_owner::AudioEngineOwner::new(),
        prep,
        sample_cache: rodio_engine_source::SampleDecodeCache::new(),
        #[cfg(board_not_orange)]
        route_registry: crate::audio_route::new_registry(AudioOutputSet::jack()),
        selected_outputs: crate::audio_route::SelectedOutputs::new(AudioOutputSet::jack()),
        prep_result_rx: Arc::new(Mutex::new(prep_result_rx)),
        recorder: Arc::new(Mutex::new(crate::audio_recording::recording_session(
            std::env::temp_dir().join("octessera-sample-prep-recordings"),
            std::env::temp_dir().join("octessera-sample-prep-screen-recordings"),
        ))),
        mix_taps: Arc::new(RwLock::new(super::audio_output::MixTaps::default())),
        recording_oled: Arc::new(RwLock::new(None)),
        accepted_oled_frame: Arc::new(RwLock::new(None)),
        accepted_leds: Arc::new(RwLock::new(None)),
    };
    crate::host_audio_prep::spawn_audio_control_worker(control_rx, service.clone(), prep_result_tx);
    service
}

#[cfg(all(test, board_orange))]
pub(crate) fn test_service_with_prep_sender() -> (
    AudioService,
    AudioControlReceiver,
    EngineEventReceiver,
    Sender<HostMessage>,
) {
    test_service_with_recording_dir(
        std::env::temp_dir().join("octessera-orange-sample-prep-recordings"),
    )
}

#[cfg(all(test, board_orange))]
pub(crate) fn test_service_with_outputs(outputs: AudioOutputSet) -> AudioService {
    let (service, _, _, _) = test_service_with_recording_dir(
        std::env::temp_dir().join("octessera-orange-gate-recordings"),
    );
    service.set_audio_outputs(outputs);
    service
}

#[cfg(test)]
pub(crate) fn test_service_with_recording_dir(
    recording_dir: std::path::PathBuf,
) -> (
    AudioService,
    AudioControlReceiver,
    EngineEventReceiver,
    Sender<HostMessage>,
) {
    test_service_with_recorder(crate::audio_recording::recording_session(
        recording_dir.clone(),
        recording_dir,
    ))
}

#[cfg(test)]
pub(crate) fn test_service_with_recorder(
    recorder: media_recording::RecordingSession,
) -> (
    AudioService,
    AudioControlReceiver,
    EngineEventReceiver,
    Sender<HostMessage>,
) {
    let (event_tx, event_rx) = event_queue();
    let (prep, control_rx) = playback_runtime::audio_prep::audio_prep_channel();
    let (prep_result_tx, prep_result_rx) = std::sync::mpsc::channel();
    let service = AudioService {
        engine: crate::audio_engine_owner::AudioEngineOwner::attached(event_tx),
        prep,
        sample_cache: rodio_engine_source::SampleDecodeCache::new(),
        #[cfg(board_not_orange)]
        route_registry: crate::audio_route::new_registry(AudioOutputSet::jack()),
        selected_outputs: crate::audio_route::SelectedOutputs::new(AudioOutputSet::jack()),
        prep_result_rx: Arc::new(Mutex::new(prep_result_rx)),
        recorder: Arc::new(Mutex::new(recorder)),
        mix_taps: Arc::new(RwLock::new(super::audio_output::MixTaps::default())),
        recording_oled: Arc::new(RwLock::new(None)),
        accepted_oled_frame: Arc::new(RwLock::new(None)),
        accepted_leds: Arc::new(RwLock::new(None)),
    };
    (service, control_rx, event_rx, prep_result_tx)
}

#[test]
fn restore_preflight_finalizes_active_recording() {
    let service = test_service_for_sample_prep();
    service.start_recording(1).unwrap();
    assert!(service.is_recording().unwrap());
    service.prepare_restore().unwrap();
    assert!(!service.is_recording().unwrap());
}

#[cfg(board_not_orange)]
#[test]
fn raspberry_optional_route_fault_does_not_block_jack_readiness() {
    let service = test_service_for_sample_prep();
    service.set_audio_outputs(AudioOutputSet::from_flags(true, true, false).unwrap());
    crate::audio_route::set_status(
        &service.route_registry,
        AudioSink::Jack,
        crate::audio_route::AudioRouteStatus::Active,
    );
    crate::audio_route::set_status(
        &service.route_registry,
        AudioSink::Usb,
        crate::audio_route::AudioRouteStatus::Faulted,
    );

    assert!(service.ensure_route_readiness().is_ok());
}
