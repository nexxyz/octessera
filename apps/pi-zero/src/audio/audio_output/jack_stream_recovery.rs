use super::audio_output_open::OpenedAudioSink;
use crate::audio_engine_owner::AudioEngineOwner;
use crate::audio_stream_health::{AudioStreamHealth, AudioStreamStatus};

/// Owns the required Jack stream on both boards. A lost stream is terminal: the controller lets
/// go of the playing engine once, and the board loop ends in the audio fault.
pub(super) struct JackRecoveryController {
    health: AudioStreamHealth,
    current: Option<OpenedAudioSink>,
    engine: AudioEngineOwner,
}

impl JackRecoveryController {
    /// Takes the opened Jack stream and attaches the engine to it.
    pub(super) fn new(initial: OpenedAudioSink, engine: AudioEngineOwner) -> Result<Self, String> {
        let engine_tx = initial
            .engine_tx
            .clone()
            .ok_or("Jack engine event sender is missing")?;
        engine.attach(engine_tx)?;
        Ok(Self {
            health: initial.health.clone(),
            current: Some(initial),
            engine,
        })
    }

    /// True on the step that lets go of the engine of a lost stream, whose sound ends there.
    pub(super) fn detach_if_lost(&mut self) -> bool {
        if self.current.is_none() || !self.health.external_is_terminal() {
            return false;
        }
        self.engine.detach();
        drop(self.current.take());
        true
    }

    pub(super) fn device_status(&self) -> AudioStreamStatus {
        self.health.external_status()
    }

    pub(super) fn runtime_status(&self) -> AudioStreamStatus {
        self.health.runtime_status()
    }

    pub(super) fn report_runtime_terminal(&self) {
        self.health.log_worker_terminal_once();
    }
}
