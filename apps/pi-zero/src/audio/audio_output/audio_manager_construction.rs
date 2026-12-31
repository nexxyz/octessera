use super::audio_output_open::OpenedAudioSink;
use super::*;
use crate::audio_recording::recording_session;
use crate::audio_route::RouteOpenError;
use crate::audio_stream_health::AudioStreamHealth;
use rodio_engine_source::{AudioLoadStatusSender, PcmMirrorProducers};

impl AudioManager {
    pub(super) fn new_with_opener(
        profile: AudioProfile,
        outputs: AudioOutputSet,
        open_jack: impl FnOnce(
            AudioProfile,
            AudioStreamHealth,
            Option<MixTapState>,
            Option<AudioLoadStatusSender>,
            PcmMirrorProducers,
        ) -> Result<OpenedAudioSink, RouteOpenError>,
    ) -> Result<Self, String> {
        let (prep, control_rx) = playback_runtime::audio_prep::audio_prep_channel();
        let (prep_result_tx, prep_result_rx) = mpsc::channel::<HostMessage>();
        let (load_tx, load_rx) = rodio_engine_source::audio_load_status_channel();
        let selected_outputs = SelectedOutputs::new(outputs);
        let side_producers = [new_pcm_mirror().producer, new_pcm_mirror().producer];
        for sink in [AudioSink::Usb, AudioSink::Hdmi] {
            if !AudioSink::selected(outputs).contains(&sink) {
                side_producers[mirror_index(sink).expect("side mirror index")].invalidate();
            }
        }
        let engine = AudioEngineOwner::new();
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
        .map_err(|error| error.to_string())?;
        let service = AudioService {
            engine: engine.clone(),
            prep,
            sample_cache: rodio_engine_source::SampleDecodeCache::new(),
            prep_result_rx: Arc::new(Mutex::new(prep_result_rx)),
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
                sink,
                side_producers[mirror_index(sink).expect("side mirror index")].clone(),
                selected_outputs.clone(),
            )
        });
        let jack_stream = JackStream::new(jack, engine)?;
        Ok(Self {
            service,
            jack_stream,
            load_rx: Some(load_rx),
            _optional_recovery: optional_recovery,
        })
    }
}
