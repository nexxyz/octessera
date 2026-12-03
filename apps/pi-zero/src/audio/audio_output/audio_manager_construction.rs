use super::jack_stream_recovery::{system_clock, JackRecoveryDependencies};
use super::*;
use crate::audio_recording::recording_session;

impl AudioManager {
    pub(super) fn new_with_opener(
        profile: AudioProfile,
        policy: AudioOpenPolicy,
        open_jack: JackStreamOpener,
        route_registry: AudioRouteRegistry,
    ) -> Result<Self, String> {
        let AudioOpenPolicy::Outputs(outputs) = policy;
        require_jack_output(outputs)?;
        let (control_tx, control_rx) = mpsc::sync_channel::<AudioControlRequest>(32);
        let (prep_result_tx, prep_result_rx) = mpsc::channel::<HostMessage>();
        let (load_tx, load_rx) = rodio_engine_source::audio_load_status_channel();
        let selected_outputs = SelectedOutputs::new(outputs);
        let side_producers = [new_pcm_mirror().producer, new_pcm_mirror().producer];
        for sink in [AudioSink::Usb, AudioSink::Hdmi] {
            if !AudioSink::selected(outputs).contains(&sink) {
                side_producers[mirror_index(sink).expect("side mirror index")].invalidate();
            }
        }
        let engine = AudioEngineOwner::new(ReplayCache::default());
        let recorder = Arc::new(Mutex::new(recording_session(
            recordings_dir(),
            screen_recordings_dir(),
        )));
        let mix_taps = Arc::new(RwLock::new(super::MixTaps::default()));
        let recording_oled = Arc::new(RwLock::new(None));
        let jack = open_jack(
            profile,
            super::audio_output_open::jack_stream_health(),
            Some(mix_taps.clone()),
            Some(load_tx.clone()),
            side_producers.clone().map(Some),
        )
        .inspect_err(|error| set_status(&route_registry, AudioSink::Jack, error.status()))
        .map_err(|error| error.to_string())?;
        set_status(
            &route_registry,
            AudioSink::Jack,
            crate::audio_route::AudioRouteStatus::Active,
        );
        let service = AudioService {
            engine: engine.clone(),
            control_tx,
            config_revision: Arc::new(AtomicU64::new(0)),
            sample_cache: rodio_engine_source::SampleDecodeCache::new(),
            sample_bank_signature: Arc::new(Mutex::new(String::new())),
            preview_generation: Arc::new(AtomicU64::new(0)),
            preview_latest: Arc::new(Mutex::new(None)),
            next_sequence: Arc::new(AtomicU64::new(0)),
            latest_full_sequence: Arc::new(AtomicU64::new(0)),
            generations: Arc::new(Mutex::new(crate::audio::AudioGenerationState::default())),
            prep_result_rx: Arc::new(Mutex::new(prep_result_rx)),
            #[cfg(board_not_orange)]
            route_registry: route_registry.clone(),
            selected_outputs: selected_outputs.clone(),
            recorder,
            mix_taps: mix_taps.clone(),
            recording_oled: recording_oled.clone(),
            accepted_oled_frame: Arc::new(RwLock::new(None)),
            accepted_leds: Arc::new(RwLock::new(None)),
        };
        crate::host_audio_prep::spawn_audio_control_worker(
            control_rx,
            service.clone(),
            prep_result_tx,
        );
        let optional_recovery = [AudioSink::Usb, AudioSink::Hdmi].map(|sink| {
            audio_optional_recovery::spawn(
                profile,
                route_registry.clone(),
                sink,
                side_producers[mirror_index(sink).expect("side mirror index")].clone(),
                selected_outputs.clone(),
            )
        });
        let jack_recovery = JackRecoveryController::new(
            jack,
            JackRecoveryDependencies {
                profile,
                engine,
                mix_taps: Some(mix_taps),
                mirror_producers: side_producers.map(Some),
                opener: open_jack,
                clock: system_clock(),
            },
        )?;
        Ok(Self {
            service,
            route_registry,
            jack_recovery,
            load_tx,
            load_rx: Some(load_rx),
            load_status_reset_pending: false,
            _optional_recovery: optional_recovery,
        })
    }
}
