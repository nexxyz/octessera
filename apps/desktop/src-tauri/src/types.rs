use crate::contained_audio_source::ContainedAudioSource;
use crate::recording::{RecordingEngineSource, RecordingTapState};
use playback_runtime::{RunnerMessage, RuntimeAdapterError};
use realtime_engine::synth::DEFAULT_AUDIO_SAMPLE_RATE;
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::cpal::Device;
use rodio::{OutputStream, Sink, Source};
use rodio_engine_source::{AudioLoadStatusSender, EngineEventReceiver, EngineSource};
use serde_json::Value;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// The engine every desktop output pulls; it outlives an output that is lost and reopened.
pub(crate) struct SharedEngine {
    pub(crate) source: Arc<Mutex<RecordingEngineSource>>,
    pub(crate) block_samples: usize,
    /// Blocks pulled by the current output.
    pub(crate) pulls: Arc<AtomicU64>,
}

impl SharedEngine {
    pub(crate) fn new(
        control_rx: EngineEventReceiver,
        load_tx: AudioLoadStatusSender,
        recording_tap: RecordingTapState,
    ) -> Self {
        let mut engine = EngineSource::with_load_status_tx(
            control_rx,
            DEFAULT_AUDIO_SAMPLE_RATE,
            Some(load_tx),
            crate::runtime_worker::DESKTOP_AUTO_START_LOADS,
        );
        engine.set_late_timed_events_counter(rodio_engine_source::late_timed_events_counter());
        let block_samples = engine.block_frames() * usize::from(engine.channels());
        Self {
            source: Arc::new(Mutex::new(RecordingEngineSource::new(
                engine,
                recording_tap,
            ))),
            block_samples,
            pulls: Arc::new(AtomicU64::new(0)),
        }
    }
}

/// One output device playing the shared engine.
pub(crate) struct AudioRuntime {
    _stream: OutputStream,
    sink: Sink,
}

impl AudioRuntime {
    /// Opens `device`, or the system default, in silence; the closure returned starts the engine
    /// on it.
    pub(crate) fn open(
        device: Option<&Device>,
        engine: &SharedEngine,
        failure_tx: Sender<RuntimeAdapterError>,
    ) -> Result<impl FnOnce() -> Self, String> {
        let (stream, handle) = match device {
            None => OutputStream::try_default(),
            Some(device) => OutputStream::try_from_device(device),
        }
        .map_err(|e| format!("audio init failed: {e}"))?;
        let sink = Sink::try_new(&handle).map_err(|e| format!("sink create failed: {e}"))?;
        let source = ContainedAudioSource::new(
            engine.source.clone(),
            engine.block_samples,
            engine.pulls.clone(),
            failure_tx,
        );
        Ok(move || {
            sink.append(source);
            sink.play();
            Self {
                _stream: stream,
                sink,
            }
        })
    }
}

/// The computer's outputs by name, the only identity cpal 0.15 gives them; a second one of the
/// same name gets a number.
pub(crate) fn output_devices() -> Vec<(String, Device)> {
    let Ok(devices) = rodio::cpal::default_host().output_devices() else {
        return Vec::new();
    };
    let named = devices.filter_map(|device| Some((device.name().ok()?, device)));
    number_repeated_names(named)
}

fn number_repeated_names<T>(devices: impl Iterator<Item = (String, T)>) -> Vec<(String, T)> {
    let mut numbered: Vec<(String, T)> = Vec::new();
    for (name, device) in devices {
        let label = std::iter::once(name.clone())
            .chain((2..).map(|number| format!("{name} {number}")))
            .find(|label| numbered.iter().all(|(used, _)| used != label))
            .unwrap_or(name);
        numbered.push((label, device));
    }
    numbered
}

impl Drop for AudioRuntime {
    fn drop(&mut self) {
        self.sink.stop();
    }
}

pub(crate) const RUNTIME_MESSAGES_EVENT: &str = "runtime_messages";
pub(crate) const RUNTIME_UI_REFRESH_MS: u64 = 100;

#[derive(Clone, serde::Serialize)]
pub(crate) struct RuntimeMessagesPayload {
    pub(crate) seq: u64,
    pub(crate) messages: Vec<Value>,
}

pub(crate) fn encode_runtime_responses(
    responses: Vec<RunnerMessage>,
) -> Result<Vec<Value>, String> {
    responses
        .into_iter()
        .map(|r| {
            serde_json::to_value(r).map_err(|e| format!("failed to encode runtime response: {e}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::number_repeated_names;

    #[test]
    fn outputs_of_the_same_name_are_numbered() {
        let names = ["DAC", "TV", "DAC", "DAC 2", "DAC"];
        let numbered = number_repeated_names(names.map(|name| (name.to_owned(), ())).into_iter());
        let labels: Vec<_> = numbered.iter().map(|(label, ())| label.as_str()).collect();
        assert_eq!(labels, ["DAC", "TV", "DAC 2", "DAC 2 2", "DAC 3"]);
    }
}
