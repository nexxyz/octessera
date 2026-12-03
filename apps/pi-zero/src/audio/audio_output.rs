use super::{AudioControlRequest, AudioService};
use crate::audio_engine_owner::AudioEngineOwner;
use crate::audio_replay::ReplayCache;
use crate::audio_route::{new_registry, set_status, AudioRouteRegistry, SelectedOutputs};
mod audio_sink;
pub(crate) use audio_sink::AudioSink;
mod audio_load_status;
mod audio_manager_construction;
mod audio_optional_recovery;
mod audio_output_open;
mod audio_profile;
mod audio_stream_lifecycle;
mod cpal_audio_callback;
mod cpal_audio_output;
#[cfg(test)]
mod direct_cpal_tests;
mod jack_recovery_service;
mod jack_stream_recovery;
#[cfg(test)]
mod jack_stream_recovery_tests;
use audio_output_open::recordings_dir;
use audio_output_open::screen_recordings_dir;
use audio_output_open::{open_jack_sink, JackStreamOpener};
pub(crate) use audio_profile::sequenced_output_delay;
use audio_profile::AudioProfile;
use cpal_audio_output::probe_cpal_sink;
use jack_stream_recovery::JackRecoveryController;
use media_recording::RecordingTap;
use playback_runtime::AudioOutputSet;
use playback_runtime::HostMessage;
use rodio_engine_source::new_pcm_mirror;
use rodio_engine_source::{AudioLoadStatusReceiver, AudioLoadStatusSender};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc;
use std::sync::RwLock;
use std::sync::{Arc, Mutex};

const JACK_AUDIO_REQUIRED_ERROR: &str = "Jack Audio is always on";

pub struct AudioManager {
    service: AudioService,
    route_registry: AudioRouteRegistry,
    jack_recovery: JackRecoveryController,
    load_tx: AudioLoadStatusSender,
    load_rx: Option<AudioLoadStatusReceiver>,
    load_status_reset_pending: bool,
    _optional_recovery: [audio_optional_recovery::OptionalRecoveryWorker; 2],
}

#[derive(Clone, Copy)]
enum AudioOpenPolicy {
    Outputs(AudioOutputSet),
}

fn require_jack_output(outputs: AudioOutputSet) -> Result<(), String> {
    outputs
        .dac()
        .then_some(())
        .ok_or_else(|| JACK_AUDIO_REQUIRED_ERROR.into())
}

fn mirror_index(sink: AudioSink) -> Option<usize> {
    match sink {
        AudioSink::Jack => None,
        AudioSink::Usb => Some(0),
        AudioSink::Hdmi => Some(1),
    }
}

/// Copies of the final mix taken in the primary callback: the recorder and
/// the Bluetooth monitor. Both are bounded and never block the callback.
#[derive(Default)]
pub(crate) struct MixTaps {
    pub(crate) recording: Option<RecordingTap>,
    pub(crate) monitor: Option<RecordingTap>,
}

pub(crate) type MixTapState = Arc<RwLock<MixTaps>>;

impl AudioManager {
    pub fn new(
        optimization: playback_runtime::AudioOptimization,
        outputs: AudioOutputSet,
    ) -> Result<Self, String> {
        require_jack_output(outputs)?;
        let route_registry = new_registry(outputs);
        if let Err(error) = probe_cpal_sink(AudioSink::Jack) {
            set_status(&route_registry, AudioSink::Jack, error.status());
            return Err(error.to_string());
        }
        crate::audio_recording::spawn_partial_take_repair([
            recordings_dir(),
            screen_recordings_dir(),
        ]);
        Self::new_with_opener(
            AudioProfile::from_optimization(optimization),
            AudioOpenPolicy::Outputs(outputs),
            Arc::new(open_jack_sink),
            route_registry,
        )
    }

    pub fn service(&self) -> AudioService {
        self.service.clone()
    }
}

#[cfg(all(test, board_orange))]
mod audio_load_status_tests;
#[cfg(all(test, board_raspberry))]
mod raspberry_audio_load_status_tests;
#[cfg(test)]
mod tests;
