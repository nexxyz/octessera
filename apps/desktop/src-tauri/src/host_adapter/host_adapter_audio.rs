use crate::audio_prep_service::AudioPrepEnqueueResult;
use crate::host_adapter::DesktopPlaybackHostAdapter;
use playback_runtime::{
    apply_runtime_audio_command, MomentaryFxTypes, RuntimeAdapterError, RuntimeAudioCommand,
    RuntimeAudioCommandHost, RuntimeOperation,
};
use rodio_engine_source::{EngineEvent, QueueSendError};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn audio_queue_error(
    error: QueueSendError,
    operation: RuntimeOperation,
) -> RuntimeAdapterError {
    match error {
        QueueSendError::Full { .. } => {
            RuntimeAdapterError::audio_queue_full(operation, error.to_string())
        }
        QueueSendError::Disconnected { .. } => {
            RuntimeAdapterError::audio_thread_stopped(operation, error.to_string())
        }
    }
}

impl DesktopPlaybackHostAdapter {
    #[cfg(feature = "headless")]
    pub(crate) fn audio_prep_drained(&self) -> bool {
        self.audio.audio_control.is_drained()
    }

    pub(super) fn handle_runtime_audio_command(
        &mut self,
        command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        apply_runtime_audio_command(self, command)
    }
}

impl RuntimeAudioCommandHost for DesktopPlaybackHostAdapter {
    fn send_audio_event(&mut self, event: EngineEvent) -> Result<(), RuntimeAdapterError> {
        self.send_engine_event(event, RuntimeOperation::AudioCommand)
    }

    fn enqueue_full_config(
        &mut self,
        revision: u64,
        generation: u64,
        request_id: Option<String>,
        config: Value,
    ) -> Result<(), RuntimeAdapterError> {
        prep_result(
            self.audio
                .audio_control
                .enqueue_full_config(revision, generation, request_id, config),
            "full audio configuration",
        )
    }

    fn enqueue_instrument_slot(
        &mut self,
        instrument_slot: usize,
        generation: u64,
        config: Value,
    ) -> Result<(), RuntimeAdapterError> {
        prep_result(
            self.audio
                .audio_control
                .enqueue_instrument_slot(instrument_slot, generation, config),
            "instrument configuration",
        )
    }

    fn enqueue_fx_bus_slot(
        &mut self,
        bus_index: usize,
        slot_index: usize,
        generation: u64,
        fx_type: String,
        params: BTreeMap<String, Value>,
    ) -> Result<(), RuntimeAdapterError> {
        prep_result(
            self.audio
                .audio_control
                .enqueue_fx_bus_slot(bus_index, slot_index, generation, fx_type, params),
            "FX bus configuration",
        )
    }

    fn enqueue_global_fx_slot(
        &mut self,
        slot_index: usize,
        generation: u64,
        fx_type: String,
        params: BTreeMap<String, Value>,
    ) -> Result<(), RuntimeAdapterError> {
        prep_result(
            self.audio
                .audio_control
                .enqueue_global_fx_slot(slot_index, generation, fx_type, params),
            "global FX configuration",
        )
    }

    fn enqueue_sample_preview(
        &mut self,
        instrument_slot: usize,
        path: String,
        velocity: u8,
    ) -> Result<(), RuntimeAdapterError> {
        prep_result(
            self.audio
                .audio_control
                .enqueue_sample_preview(instrument_slot, path, velocity),
            "sample preview",
        )
    }

    fn momentary_fx_types(&mut self) -> &mut MomentaryFxTypes {
        &mut self.momentary_fx_types
    }
}

fn prep_result(result: AudioPrepEnqueueResult, operation: &str) -> Result<(), RuntimeAdapterError> {
    match result {
        AudioPrepEnqueueResult::Accepted => Ok(()),
        AudioPrepEnqueueResult::Full => {
            Err(RuntimeAdapterError::audio_preparation_queue_full(operation))
        }
        AudioPrepEnqueueResult::Disconnected => Err(
            RuntimeAdapterError::audio_preparation_queue_disconnected(operation),
        ),
    }
}
