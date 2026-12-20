use crate::audio_engine_owner::AudioEngineOwner;
use crate::audio_route::SelectedOutputs;
#[cfg(board_not_orange)]
use crate::audio_route::{readiness as route_readiness, AudioRouteRegistry};
use media_recording::OledIngress;
use media_recording::RecordingSession;
mod audio_defaults;
mod audio_error;
mod audio_output;
mod audio_recording_service;
pub(crate) use audio_defaults::default_pi_instruments;
use audio_error::audio_queue_error;
#[cfg(feature = "profiling")]
pub(crate) use audio_output::AudioProfile;
#[cfg(test)]
pub(crate) use audio_output::MixTaps;
pub(crate) use audio_output::{sequenced_output_delay, AudioManager, AudioSink, MixTapState};
#[cfg(test)]
use playback_runtime::audio_prep::AudioPrepReceiver;
use playback_runtime::audio_prep::{AudioPrepHost, AudioPrepQueue};
use playback_runtime::AudioOutputSet;
use playback_runtime::{HostMessage, RuntimeAdapterError, SampleLoadError};
use rodio_engine_source::EngineEvent;
#[cfg(test)]
use rodio_engine_source::{event_queue, EngineEventReceiver};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::RwLock;
use std::sync::{Arc, Mutex};

#[cfg(test)]
pub(crate) type AudioControlReceiver = AudioPrepReceiver<PathBuf>;

#[derive(Clone)]
pub struct AudioService {
    engine: AudioEngineOwner,
    pub prep: AudioPrepQueue<PathBuf>,
    pub sample_cache: rodio_engine_source::SampleDecodeCache,
    #[cfg(board_not_orange)]
    route_registry: AudioRouteRegistry,
    selected_outputs: Arc<SelectedOutputs>,
    prep_result_rx: Arc<Mutex<Receiver<HostMessage>>>,
    recorder: Arc<Mutex<RecordingSession>>,
    mix_taps: audio_output::MixTapState,
    recording_oled: Arc<RwLock<Option<OledIngress>>>,
    accepted_oled_frame: Arc<RwLock<Option<PhysicalOledFrame>>>,
    accepted_leds: Arc<RwLock<Option<media_recording::LedColors>>>,
}

#[derive(Clone)]
struct PhysicalOledFrame {
    revision: u64,
    pixels: Arc<[u8]>,
}

impl AudioService {
    pub fn send(&self, event: EngineEvent) -> Result<(), RuntimeAdapterError> {
        self.engine.send(event).map_err(audio_queue_error)
    }

    pub fn send_realtime(&self, event: EngineEvent) -> Result<(), RuntimeAdapterError> {
        self.engine.send(event).map_err(audio_queue_error)
    }

    /// Ends every note and drops a sample preview still loading, so nothing sounds after it.
    pub fn silence(&self) -> Result<(), RuntimeAdapterError> {
        self.prep.drop_pending_preview();
        self.send_realtime(EngineEvent::AllNotesOff)
    }

    pub fn drain_prep_results(&self, max_results: usize) -> Vec<HostMessage> {
        let Ok(results) = self.prep_result_rx.lock() else {
            return Vec::new();
        };
        let mut output = Vec::new();
        for _ in 0..max_results {
            match results.try_recv() {
                Ok(result) => output.push(result),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        output
    }

    #[cfg(board_not_orange)]
    pub(crate) fn ensure_route_readiness(&self) -> Result<(), String> {
        route_readiness(self.audio_outputs(), &self.route_registry)
    }

    pub(crate) fn audio_outputs(&self) -> AudioOutputSet {
        self.selected_outputs.get().0
    }

    /// Starts and stops the USB and HDMI side outputs; the Jack stream keeps running.
    pub(crate) fn set_audio_outputs(&self, outputs: AudioOutputSet) {
        self.selected_outputs.set(outputs);
    }
}

impl AudioPrepHost for AudioService {
    type SampleRoot = PathBuf;

    fn load_sample(
        &self,
        samples_dir: &PathBuf,
        path: &str,
    ) -> Result<realtime_engine::synth::SampleBuffer, SampleLoadError> {
        crate::sample_loading::load_sample(&self.sample_cache, samples_dir, path)
    }

    fn send_prepared(&self, event: EngineEvent) -> Result<(), RuntimeAdapterError> {
        self.send(event)
    }
}

#[cfg(all(test, board_not_orange))]
pub(crate) use tests::test_service_with_prep_result_sender;
#[cfg(all(test, board_not_orange))]
pub(crate) use tests::test_service_with_prep_worker;
#[cfg(all(test, board_orange))]
pub(crate) use tests::{test_service, test_service_with_outputs, test_service_with_prep_sender};
#[cfg(test)]
pub(crate) use tests::{
    test_service_for_sample_prep, test_service_with_recorder, test_service_with_recording_dir,
};

#[cfg(test)]
mod audio_oled_recording_tests;
#[cfg(test)]
mod tests;
