mod host_adapter_construction;
mod host_adapter_device_config;
mod host_adapter_recording;
mod host_adapter_store;
#[cfg(board_orange)]
mod orange_construction;

use crate::audio::AudioService;
use crate::audio_event::{musical_event_to_engine_event, tile_hit_to_engine_event};
use crate::host_audio_command::send_audio_command;
use crate::midi_host::RuntimeOutputSink;
use crate::pi_host_core::{
    failure_message, power_save_result, shutdown_pending_messages, unsupported_messages, PiHostCore,
};
use crate::platform_service::{
    dispatch_midi_effect_messages, dispatch_shared_effect, usb_sd_transfer_output_block_reason,
    PiPlatformService, PlatformJob, PlatformJobKind,
};
use playback_runtime::{
    AudioOutputSet, HostAdapter, HostMessage, MusicalEvent as RuntimeMusicalEvent,
    RuntimeAdapterError, RuntimeAudioCommand, RuntimePlatformEffect, RuntimePlatformRequest,
    RuntimeStoreResult, TileHit, UsbDataRole,
};
use rodio_engine_source::EngineEvent;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// The one host adapter for both boards; board differences live in the
/// device-apply handoff and the board's own construction.
pub struct PiHostAdapter {
    audio: Option<AudioService>,
    samples_dir: PathBuf,
    sd_card_watch: crate::sd_card_watch::SdCardWatch,
    pub(crate) core: PiHostCore,
    usb_midi_out_enabled: bool,
    audio_outputs: AudioOutputSet,
    usb_data_role: UsbDataRole,
    power_request: Option<PowerRequest>,
    pub(crate) timing_evidence: Option<crate::timing_input::TimingStudyEvidence>,
    #[cfg(feature = "profiling")]
    pub(crate) note_sent_probe: Option<crate::timing_load::NoteSentProbe>,
    bluetooth_audio: Option<crate::bluetooth::BluetoothAudioMonitor>,
    momentary_fx_types: playback_runtime::MomentaryFxTypes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerRequest {
    Reboot,
    Shutdown,
    RestartApp,
}

impl PiHostAdapter {
    pub(crate) fn handle_runtime_tile_hit(
        &mut self,
        hit: &TileHit,
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        let event = tile_hit_to_engine_event(hit, at)?;
        if self.shutdown_pending() {
            return Ok(());
        }
        if let Some(audio) = &self.audio {
            audio.send_realtime(event)
        } else {
            Ok(())
        }
    }

    pub(crate) fn handle_transfer_input(&self, message: &HostMessage) -> bool {
        self.core.handle_transfer_input(message)
    }

    pub(crate) fn take_transfer_status(&mut self) -> Option<HostMessage> {
        self.core.take_transfer_status()
    }

    pub(crate) fn poll_sd_card(&mut self, now: Instant) -> Option<HostMessage> {
        self.sd_card_watch.poll(now)
    }

    #[cfg(all(board_not_orange, any(test, feature = "profiling")))]
    pub fn new<T: Into<AudioOutputSet>>(
        audio: Option<AudioService>,
        store_dir: PathBuf,
        samples_dir: PathBuf,
        midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        usb_midi_out_enabled: bool,
        audio_outputs: T,
    ) -> Self {
        let platform_service = PiPlatformService::new(store_dir.clone(), samples_dir.clone());
        Self::with_platform_service(
            audio,
            samples_dir,
            midi_in_handler,
            usb_midi_out_enabled,
            audio_outputs.into(),
            platform_service,
        )
    }

    pub(crate) fn take_power_request(&mut self) -> Option<PowerRequest> {
        self.power_request.take()
    }

    #[cfg(all(test, board_not_orange))]
    pub(crate) fn test_set_power_request(&mut self, request: PowerRequest) {
        self.power_request = Some(request);
    }

    pub(crate) fn shutdown_pending(&self) -> bool {
        self.power_request.is_some()
    }

    pub(crate) fn save_recovery_for_power(&mut self) -> Result<(), String> {
        let recovery = self.core.take_recovery_save_status();
        power_save_result(recovery, self.stop_recording())
    }

    pub(crate) fn stop_recording(&self) -> Result<(), String> {
        self.audio
            .as_ref()
            .map_or(Ok(()), AudioService::stop_recording)
    }

    pub(crate) fn poll_recording_status(&self) -> Option<RuntimeStoreResult> {
        self.audio
            .as_ref()
            .and_then(AudioService::poll_recording_status)
    }

    #[cfg(test)]
    pub(crate) fn await_recording_status(&self) -> RuntimeStoreResult {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if let Some(result) = self.poll_recording_status() {
                return result;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "recording did not finish"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// Keeps the Bluetooth monitor copy on the speaker the runtime picked, if any.
    pub(crate) fn observe_bluetooth_audio_sink(&mut self, sink: Option<&str>) {
        let current = self
            .bluetooth_audio
            .as_ref()
            .map(|monitor| monitor.address());
        if current == sink {
            return;
        }
        self.bluetooth_audio = None;
        if let (Some(address), Some(audio)) = (sink, &self.audio) {
            self.bluetooth_audio = Some(crate::bluetooth::BluetoothAudioMonitor::start(
                address,
                audio.mix_taps(),
                realtime_engine::synth::DEFAULT_AUDIO_SAMPLE_RATE,
            ));
        }
    }

    pub(crate) fn audio_service(&self) -> Option<AudioService> {
        self.audio.clone()
    }

    pub(crate) fn drain_platform_results(&self, max_results: usize) -> Vec<HostMessage> {
        let mut results = self.core.platform_service.drain_results(max_results);
        if results.len() < max_results {
            if let Some(audio) = &self.audio {
                results.extend(audio.drain_prep_results(max_results - results.len()));
            }
        }
        results
    }

    fn request_power(
        &mut self,
        request: &RuntimePlatformRequest,
        power_request: PowerRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        if let Err(error) = self.core.recovery_save_ready() {
            return Ok(vec![failure_message(request, error)]);
        }
        let recording_result = self.stop_recording_for_transition(request)?;
        self.power_request = Some(power_request);
        Ok(recording_result
            .into_iter()
            .map(|result| HostMessage::RuntimeResult { result })
            .collect())
    }

    fn start_usb_sd_transfer(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        if self.usb_data_role == UsbDataRole::Host {
            return Ok(vec![usb_sd_transfer_unavailable(request)]);
        }
        if let Some(reason) =
            usb_sd_transfer_output_block_reason(self.audio_outputs.usb(), self.usb_midi_out_enabled)
        {
            return Ok(vec![failure_message(request, reason.into())]);
        }
        if self
            .audio
            .as_ref()
            .map(AudioService::is_recording)
            .transpose()?
            .unwrap_or(false)
        {
            return Ok(vec![failure_message(
                request,
                "USB SD2 transfer blocked while recording is active".into(),
            )]);
        }
        self.silence_internal_audio()?;
        self.panic_external_midi()?;
        let job = PlatformJob::new(request.clone(), PlatformJobKind::UsbSdTransferStart);
        // Past the silence, a queue failure answers as the transfer job's own failure does.
        Ok(match self.core.platform_service.enqueue(job) {
            Ok(()) => Vec::new(),
            Err(message) => vec![HostMessage::RuntimeResult {
                result: RuntimeStoreResult::StoreError {
                    message: format!("USB SD2 transfer start queue failed: {message}"),
                },
            }],
        })
    }
}

fn usb_sd_transfer_unavailable(request: &RuntimePlatformRequest) -> HostMessage {
    HostMessage::RuntimeResult {
        result: RuntimeStoreResult::RuntimeFailure {
            error: playback_runtime::RuntimeErrorFacts::new(
                playback_runtime::RuntimeErrorDomain::Runtime,
                playback_runtime::RuntimeErrorCode::Unavailable,
                playback_runtime::RuntimeOperation::RuntimeDispatch,
                Some("USB SD2 transfer is unavailable while USB data role is host".into()),
            )
            .with_identity(Some(request.request_id.clone()), request.revision),
        },
    }
}

impl crate::timing_input::TimingHost for PiHostAdapter {
    #[cfg(board_not_orange)]
    const STUDY_BOARD: &'static str = "Raspberry";
    #[cfg(board_not_orange)]
    const REPORT_PREFIX: &'static str = "raspberry-autoaux";
    #[cfg(board_orange)]
    const STUDY_BOARD: &'static str = "Orange";
    #[cfg(board_orange)]
    const REPORT_PREFIX: &'static str = "orange-autoaux";

    fn timing_evidence(&mut self) -> &mut Option<crate::timing_input::TimingStudyEvidence> {
        &mut self.timing_evidence
    }
}

impl HostAdapter for PiHostAdapter {
    fn handle_musical_event(
        &mut self,
        event: &RuntimeMusicalEvent,
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        if self.shutdown_pending() {
            return Ok(());
        }
        let Some(audio) = &self.audio else {
            return Ok(());
        };
        audio.send_realtime(musical_event_to_engine_event(event, at))?;
        #[cfg(feature = "profiling")]
        if let Some(probe) = self.note_sent_probe.as_mut() {
            probe.observe(event);
        }
        Ok(())
    }

    fn handle_tile_hit(
        &mut self,
        hit: &TileHit,
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.handle_runtime_tile_hit(hit, at)
    }

    fn handle_platform_effect(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        if self.shutdown_pending() {
            return Ok(shutdown_pending_messages(request));
        }
        if let Some(result) = dispatch_shared_effect(&self.core.platform_service, request) {
            return Ok(result);
        }
        if let Some(messages) = dispatch_midi_effect_messages(&mut self.core.midi, &request.effect)
        {
            return Ok(messages);
        }
        if let Some(messages) = self.core.handle_store_effect(request) {
            return Ok(messages);
        }
        let result = match &request.effect {
            RuntimePlatformEffect::ApplyDeviceConfig { payload } => {
                return Ok(self.apply_device_config(request, payload));
            }
            RuntimePlatformEffect::RecordingStartAudio { .. }
            | RuntimePlatformEffect::RecordingStartAudioOled { .. }
            | RuntimePlatformEffect::RecordingStop => return self.handle_recording_effect(request),
            RuntimePlatformEffect::UsbSdTransferStart => {
                return self.start_usb_sd_transfer(request);
            }
            RuntimePlatformEffect::MidiPanic => {
                self.silence_internal_audio()?;
                self.core.midi_panic_status()
            }
            RuntimePlatformEffect::Reboot => {
                return self.request_power(request, PowerRequest::Reboot);
            }
            RuntimePlatformEffect::Shutdown => {
                return self.request_power(request, PowerRequest::Shutdown);
            }
            RuntimePlatformEffect::RestartApp => {
                return self.request_power(request, PowerRequest::RestartApp);
            }
            RuntimePlatformEffect::AudioCommand { command } => {
                self.handle_audio_command(command)?;
                return Ok(Vec::new());
            }
            _ => return Ok(unsupported_messages(request)),
        };
        Ok(vec![HostMessage::RuntimeResult { result }])
    }

    fn acknowledge_restored_state(&mut self) -> Result<(), RuntimeAdapterError> {
        self.core.platform_service.acknowledge_restored_state();
        Ok(())
    }

    fn handle_audio_command(
        &mut self,
        command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        if self.shutdown_pending() {
            return Ok(());
        }
        send_audio_command(
            self.audio.as_ref(),
            &mut self.momentary_fx_types,
            command,
            &self.samples_dir,
        )?;
        if let Some(evidence) = self.timing_evidence.as_mut() {
            evidence.record_command(command);
        }
        Ok(())
    }
    fn handle_midi_message(
        &mut self,
        bytes: &[u8],
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        if self.shutdown_pending() {
            return Ok(());
        }
        self.core.send_midi(bytes, at)
    }

    fn flush_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        self.core.flush_midi()
    }

    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError> {
        if let Some(audio) = &self.audio {
            audio.send_realtime(EngineEvent::AllNotesOff)?;
        }
        Ok(())
    }

    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        self.core.panic_midi()
    }
}

impl RuntimeOutputSink for PiHostAdapter {
    fn dispatch_output(
        &mut self,
        playback: &mut playback_runtime::PlaybackRuntime,
        runner: &mut playback_runtime::NativeRunner,
        output: playback_runtime::RuntimeIngest,
    ) -> Result<(), String> {
        crate::runtime_output::process_runtime_output(playback, runner, self, output)
    }
}

#[cfg(test)]
mod device_config_tests;
#[cfg(all(test, board_orange))]
mod orange_tests;
#[cfg(all(test, board_orange))]
mod orange_update_tests;
#[cfg(all(test, board_not_orange))]
mod power_tests;
#[cfg(test)]
mod system_store_tests;
#[cfg(all(test, board_not_orange))]
mod tests;
