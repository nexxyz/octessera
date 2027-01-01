mod host_adapter_audio;
mod host_adapter_drum;
mod host_adapter_platform_effects;
mod host_adapter_recording;
mod host_adapter_store;

use crate::audio_prep_service::DesktopAudioControl;
use crate::audio_thread::OutputRequest;
use crate::desktop_platform_service::{
    admit_platform_service_request, DesktopPlatformServiceKind, DesktopPlatformServiceRequest,
};
use crate::midi::{MidiInputHandler, MidiInputSlot};
use crate::recording::DesktopRecording;
pub(crate) use host_adapter_audio::audio_queue_error;
use playback_runtime::{
    musical_engine_event, DeferredDefaultSave, HostAdapter, HostMessage, MomentaryFxTypes,
    MusicalEvent as RuntimeMusicalEvent, NativeRunner, PlaybackRuntime, RuntimeAdapterError,
    RuntimeAudioCommand, RuntimeErrorCode, RuntimeIngest, RuntimeOperation, RuntimePlatformRequest,
    RuntimeStoreResult, TimedMidiSender,
};
use rodio_engine_source::{EngineEvent, EngineEventSender, QueueSendError};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, SyncSender};
use std::time::{Duration, Instant};

/// How the simulator closes after a Reboot, Restart or Shutdown effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppExit {
    Quit,
    Relaunch,
}

pub(crate) struct DesktopPlaybackHostAdapter {
    pub(crate) audio: DesktopHostAudioState,
    pub(crate) midi_out: TimedMidiSender,
    pub(crate) midi_in: MidiInputSlot,
    pub(crate) midi_in_handler: MidiInputHandler,
    pub(crate) store_dir: PathBuf,
    pending_default_save: DeferredDefaultSave,
    platform_service_tx: SyncSender<DesktopPlatformServiceRequest>,
    platform_jobs_admitted: std::cell::Cell<u64>,
    selected_midi_output_id: Option<String>,
    selected_midi_input_id: Option<String>,
    midi_output_missing: bool,
    midi_input_missing: bool,
    /// The requested exit and how long the last picture stays first.
    app_exit: Option<(AppExit, Duration)>,
    momentary_fx_types: MomentaryFxTypes,
}

#[derive(Clone)]
pub(crate) struct DesktopHostAudioState {
    pub(crate) engine_tx: EngineEventSender,
    pub(crate) audio_control: DesktopAudioControl,
    pub(crate) recording: DesktopRecording,
    pub(crate) output_request_tx: Sender<OutputRequest>,
}

impl DesktopHostAudioState {
    pub(crate) fn request_output(&self, request: OutputRequest) {
        let _ = self.output_request_tx.send(request);
    }
}

impl DesktopPlaybackHostAdapter {
    pub(crate) fn new(
        audio: DesktopHostAudioState,
        midi_in: MidiInputSlot,
        midi_in_handler: MidiInputHandler,
        store_dir: PathBuf,
        platform_service_tx: SyncSender<DesktopPlatformServiceRequest>,
    ) -> Self {
        Self {
            audio,
            midi_out: TimedMidiSender::new("octessera-midi-out", || {}),
            midi_in,
            midi_in_handler,
            store_dir,
            pending_default_save: DeferredDefaultSave::default(),
            platform_service_tx,
            platform_jobs_admitted: std::cell::Cell::new(0),
            selected_midi_output_id: None,
            selected_midi_input_id: None,
            midi_output_missing: false,
            midi_input_missing: false,
            app_exit: None,
            momentary_fx_types: MomentaryFxTypes::new(),
        }
    }

    /// Writes the pending default save and finishes an active recording before the app exits.
    pub(crate) fn finish_for_exit(&mut self) -> Result<(), String> {
        let saved = self.flush_pending_default_save_now().map(|_| ());
        self.audio.recording.stop_audio()?;
        saved
    }

    /// Writes the default save still held for its delay and hands the runner its result, so the
    /// runner sends the newer save that one kept waiting, for `finish_for_exit` to write. A failed
    /// write is handed to the runner as a failure, so it sends that newer save too.
    pub(crate) fn write_held_default_save(
        &mut self,
        playback: &mut PlaybackRuntime,
        runner: &mut NativeRunner,
    ) -> Result<Vec<RuntimeIngest>, String> {
        let Some((request, written)) = self.write_held_default_entry() else {
            return Ok(Vec::new());
        };
        let result = match written {
            Ok(()) => saved_default_result(request),
            Err(refusal) => host_adapter_store::refused_write(&request, refusal, "Save default"),
        };
        let mut outputs = vec![playback.dispatch_host_message(result, runner, self)?];
        let messages = runner.flush_pending_deferred_work_now()?;
        if !messages.is_empty() {
            outputs.push(playback.dispatch_runner_messages(messages, runner, self)?);
        }
        Ok(outputs)
    }

    pub(crate) fn take_app_exit(&mut self) -> Option<(AppExit, Duration)> {
        self.app_exit.take()
    }

    pub(crate) fn flush_due_default_save(&mut self) -> Result<Vec<HostMessage>, String> {
        let Some(entry) = self.pending_default_save.take_due(Instant::now()) else {
            return Ok(Vec::new());
        };
        let payload = entry.payload;
        let request = entry.request;
        match self.save_default_payload(&payload) {
            Ok(()) => {}
            Err((RuntimeErrorCode::OperationFailed, error)) => {
                self.pending_default_save.retry(
                    playback_runtime::DeferredDefaultSaveEntry {
                        payload,
                        due_at: Instant::now(),
                        request,
                    },
                    Instant::now() + Duration::from_secs(1),
                );
                return Err(error);
            }
            Err(refusal) => {
                return Ok(vec![host_adapter_store::refused_write(
                    &request,
                    refusal,
                    "Save default",
                )]);
            }
        }
        Ok(vec![HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SaveDefaultResult {
                ok: true,
                is_auto: Some(true),
            }
            .with_identity(request.request_id, request.revision),
        }])
    }

    /// Writes the held default save now; returns its result for the runner.
    pub(crate) fn flush_pending_default_save_now(&mut self) -> Result<Vec<HostMessage>, String> {
        match self.write_held_default_entry() {
            None => Ok(Vec::new()),
            Some((request, Ok(()))) => Ok(vec![saved_default_result(request)]),
            Some((_, Err((_, error)))) => Err(error),
        }
    }

    /// Writes the held default save; one that failed to write is held again for a later write,
    /// one the System check refused is dropped.
    fn write_held_default_entry(
        &mut self,
    ) -> Option<(
        RuntimePlatformRequest,
        Result<(), host_adapter_store::PatchWriteRefusal>,
    )> {
        let entry = self.pending_default_save.take_now()?;
        let payload = entry.payload;
        let request = entry.request;
        if let Err(error) = self.save_default_payload(&payload) {
            if error.0 != RuntimeErrorCode::OperationFailed {
                return Some((request, Err(error)));
            }
            self.pending_default_save.retry(
                playback_runtime::DeferredDefaultSaveEntry {
                    payload,
                    due_at: Instant::now(),
                    request: request.clone(),
                },
                Instant::now() + Duration::from_secs(1),
            );
            return Some((request, Err(error)));
        }
        Some((request, Ok(())))
    }

    fn enqueue_platform_service_request(
        &self,
        runtime_request: &RuntimePlatformRequest,
        kind: DesktopPlatformServiceKind,
    ) -> Vec<HostMessage> {
        let request = DesktopPlatformServiceRequest::new(runtime_request.clone(), kind);
        match admit_platform_service_request(&self.platform_service_tx, request) {
            Ok(()) => {
                self.platform_jobs_admitted
                    .set(self.platform_jobs_admitted.get() + 1);
                Vec::new()
            }
            Err(messages) => messages,
        }
    }

    /// Platform service jobs handed to its worker so far; each one is answered with one batch.
    #[cfg(feature = "headless")]
    pub(crate) fn platform_jobs_admitted(&self) -> u64 {
        self.platform_jobs_admitted.get()
    }
}

impl HostAdapter for DesktopPlaybackHostAdapter {
    fn handle_musical_event(
        &mut self,
        event: &RuntimeMusicalEvent,
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.send_engine_event(
            musical_engine_event(event, at),
            RuntimeOperation::MusicalEvent,
        )
    }

    fn handle_pad_event(
        &mut self,
        event: &playback_runtime::PadEvent,
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.handle_runtime_pad_event(event, at)
    }

    fn handle_tempo_anchor(
        &mut self,
        anchor: &playback_runtime::TempoAnchor,
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.send_engine_event(anchor.engine_event(at), RuntimeOperation::MusicalEvent)
    }

    fn handle_platform_effect(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        self.handle_runtime_platform_effect(request)
    }

    fn handle_audio_command(
        &mut self,
        command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        self.handle_runtime_audio_command(command)
    }

    fn handle_midi_message(
        &mut self,
        bytes: &[u8],
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(self.midi_out.send(at, bytes)?)
    }

    fn flush_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(self.midi_out.flush()?)
    }

    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError> {
        self.audio.audio_control.drop_pending_preview();
        self.send_engine_event(EngineEvent::AllNotesOff, RuntimeOperation::AudioCommand)
    }

    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(self.midi_out.panic()?)
    }
}

impl DesktopPlaybackHostAdapter {
    pub(super) fn send_engine_event(
        &self,
        event: EngineEvent,
        operation: RuntimeOperation,
    ) -> Result<(), RuntimeAdapterError> {
        self.handle_engine_send_result(self.audio.engine_tx.send(event), operation)
    }

    pub(super) fn handle_engine_send_result(
        &self,
        result: Result<(), QueueSendError>,
        operation: RuntimeOperation,
    ) -> Result<(), RuntimeAdapterError> {
        result.map_err(|error| audio_queue_error(error, operation))
    }
}

#[cfg(test)]
mod host_adapter_tests;

fn saved_default_result(request: RuntimePlatformRequest) -> HostMessage {
    HostMessage::RuntimeResult {
        result: RuntimeStoreResult::SaveDefaultResult {
            ok: true,
            is_auto: Some(true),
        }
        .with_identity(request.request_id, request.revision),
    }
}
