use crate::host_adapter::audio_queue_error;
use crate::samples::resolve_sample_file;
use playback_runtime::audio_prep::{
    audio_prep_channel, run_audio_prep_worker, AudioPrepHost, AudioPrepQueue,
};
use playback_runtime::{HostMessage, RuntimeAdapterError, RuntimeOperation, SampleLoadError};
use realtime_engine::synth::SampleBuffer;
use rodio_engine_source::{
    EngineEvent, EngineEventSender, QueueKind, QueueSendError, SampleDecodeCache,
    SampleDecodeCacheError,
};
use std::sync::mpsc::{self, Receiver};

pub(crate) type DesktopAudioControl = AudioPrepQueue<()>;

/// The desktop's samples resolve through its bundled and user sample roots, and its prepared
/// events go straight to the engine queue.
struct DesktopPrepHost {
    engine_tx: EngineEventSender,
    sample_decode_cache: SampleDecodeCache,
}

impl AudioPrepHost for DesktopPrepHost {
    type SampleRoot = ();

    fn load_sample(&self, _: &(), path: &str) -> Result<SampleBuffer, SampleLoadError> {
        let full_path =
            resolve_sample_file(path).ok_or_else(|| SampleLoadError::Unresolved(path.into()))?;
        match self.sample_decode_cache.load(&full_path) {
            Ok(Some(buffer)) | Err(SampleDecodeCacheError::InsertionLock(buffer)) => Ok(buffer),
            Ok(None) if rodio_engine_source::sample_too_long(&full_path) => {
                Err(SampleLoadError::TooLong(path.into()))
            }
            Ok(None) | Err(SampleDecodeCacheError::LookupLock) => {
                Err(SampleLoadError::Undecodable(path.into()))
            }
        }
    }

    fn send_prepared(&self, event: EngineEvent) -> Result<(), RuntimeAdapterError> {
        self.engine_tx.send(event).map_err(|error| {
            if matches!(
                error,
                QueueSendError::Full {
                    queue: QueueKind::Musical | QueueKind::Structural,
                }
            ) {
                let _ = self.engine_tx.send(EngineEvent::AllNotesOff);
            }
            audio_queue_error(error, RuntimeOperation::AudioCommand)
        })
    }
}

pub(crate) fn spawn_desktop_audio_control(
    engine_tx: EngineEventSender,
) -> (DesktopAudioControl, Receiver<HostMessage>) {
    let (queue, receiver) = audio_prep_channel();
    let (result_tx, result_rx) = mpsc::channel();
    let host = DesktopPrepHost {
        engine_tx,
        sample_decode_cache: SampleDecodeCache::new(),
    };
    std::thread::Builder::new()
        .name("octessera-audio-prep".into())
        .spawn(move || run_audio_prep_worker(receiver, host, result_tx))
        .expect("audio prep worker should start");
    (queue, result_rx)
}

#[cfg(test)]
mod burst_order_tests;
#[cfg(test)]
mod tests;
