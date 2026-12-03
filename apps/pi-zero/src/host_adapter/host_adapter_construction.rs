use super::*;
use crate::midi_host::MidiHost;
#[cfg(all(test, board_not_orange))]
use crate::usb_config::UsbAudioOut;

impl PiHostAdapter {
    #[cfg(board_not_orange)]
    pub(crate) fn new_with_data_role<T: Into<AudioOutputSet>>(
        audio: Option<AudioService>,
        store_dir: PathBuf,
        samples_dir: PathBuf,
        midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        usb_midi_out_enabled: bool,
        audio_outputs: T,
        usb_data_role: UsbDataRole,
    ) -> Self {
        let platform_service = PiPlatformService::new(store_dir, samples_dir.clone());
        Self::with_platform_service_and_role(
            audio,
            samples_dir,
            midi_in_handler,
            usb_midi_out_enabled,
            audio_outputs.into(),
            platform_service,
            usb_data_role,
        )
    }

    #[cfg(all(test, board_not_orange))]
    pub(super) fn with_platform_service(
        audio: Option<AudioService>,
        samples_dir: PathBuf,
        midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        usb_midi_out_enabled: bool,
        audio_outputs: AudioOutputSet,
        platform_service: PiPlatformService,
    ) -> Self {
        Self::with_platform_service_and_role(
            audio,
            samples_dir,
            midi_in_handler,
            usb_midi_out_enabled,
            audio_outputs,
            platform_service,
            UsbDataRole::Gadget,
        )
    }

    pub(super) fn with_platform_service_and_role(
        audio: Option<AudioService>,
        samples_dir: PathBuf,
        midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        usb_midi_out_enabled: bool,
        audio_outputs: AudioOutputSet,
        platform_service: PiPlatformService,
        usb_data_role: UsbDataRole,
    ) -> Self {
        let restore_audio = audio.clone();
        platform_service.set_restore_preflight(Arc::new(move || {
            if let Some(audio) = &restore_audio {
                audio.prepare_restore()?;
            }
            Ok(())
        }));
        Self {
            audio,
            sd_card_watch: crate::sd_card_watch::SdCardWatch::new(
                &samples_dir,
                platform_service.store_dir(),
            ),
            samples_dir,
            core: PiHostCore::new(
                platform_service,
                MidiHost::new(midi_in_handler, usb_midi_out_enabled),
            ),
            usb_midi_out_enabled,
            audio_outputs,
            usb_data_role,
            power_request: None,
            #[cfg(feature = "profiling")]
            timing_evidence: None,
            #[cfg(feature = "profiling")]
            note_sent_probe: None,
            bluetooth_audio: None,
            momentary_fx_types: Default::default(),
        }
    }

    #[cfg(all(test, board_not_orange))]
    pub(crate) fn new_with_update_executor(
        audio: Option<AudioService>,
        store_dir: PathBuf,
        samples_dir: PathBuf,
        midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        usb_midi_out_enabled: bool,
        usb_audio_out: UsbAudioOut,
        update_executor: Arc<dyn crate::device_update::UpdateExecutor>,
    ) -> Self {
        let platform_service = PiPlatformService::new_with_update_executor(
            store_dir.clone(),
            samples_dir.clone(),
            update_executor,
        );
        Self::with_platform_service(
            audio,
            samples_dir,
            midi_in_handler,
            usb_midi_out_enabled,
            usb_audio_out.outputs(),
            platform_service,
        )
    }

    #[cfg(all(test, any(unix, windows), board_not_orange))]
    pub(crate) fn new_with_setup_environment(
        audio: Option<AudioService>,
        store_dir: PathBuf,
        samples_dir: PathBuf,
        midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        usb_midi_out_enabled: bool,
        usb_audio_out: UsbAudioOut,
        environment: crate::setup_portal::SetupPortalEnvironment,
    ) -> Self {
        let platform_service = PiPlatformService::new_with_setup_environment(
            store_dir.clone(),
            samples_dir.clone(),
            environment,
        );
        Self::with_platform_service(
            audio,
            samples_dir,
            midi_in_handler,
            usb_midi_out_enabled,
            usb_audio_out.outputs(),
            platform_service,
        )
    }

    #[cfg(test)]
    pub(crate) fn set_test_midi_backend(
        &mut self,
        output_names: impl IntoIterator<Item = String>,
        input_names: impl IntoIterator<Item = String>,
        results: impl IntoIterator<Item = Result<(), String>>,
    ) {
        self.core
            .midi
            .set_test_backend(output_names, input_names, results);
    }
}
