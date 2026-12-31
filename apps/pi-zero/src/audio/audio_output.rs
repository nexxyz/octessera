use super::AudioService;
use crate::audio_engine_owner::AudioEngineOwner;
use crate::audio_route::SelectedOutputs;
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
mod jack_stream;
mod jack_stream_service;
#[cfg(test)]
mod jack_stream_tests;
mod output_underrun;
#[cfg(feature = "profiling")]
mod voice_load_log;
use audio_output_open::open_jack_sink;
use audio_output_open::recordings_dir;
use audio_output_open::screen_recordings_dir;
pub(crate) use audio_profile::sequenced_output_delay;
pub(crate) use audio_profile::AudioProfile;
use cpal_audio_output::probe_cpal_sink;
use jack_stream::JackStream;
use media_recording::RecordingTap;
use playback_runtime::AudioOutputSet;
use playback_runtime::HostMessage;
use rodio_engine_source::new_pcm_mirror;
use rodio_engine_source::AudioLoadStatusReceiver;
use std::sync::mpsc;
use std::sync::RwLock;
use std::sync::{Arc, Mutex};

const JACK_AUDIO_REQUIRED_ERROR: &str = "Jack Audio is always on";

pub struct AudioManager {
    service: AudioService,
    jack_stream: JackStream,
    load_rx: Option<AudioLoadStatusReceiver>,
    _optional_recovery: [audio_optional_recovery::OptionalRecoveryWorker; 2],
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
        probe_cpal_sink(AudioSink::Jack).map_err(|error| error.to_string())?;
        crate::audio_recording::spawn_partial_take_repair([
            recordings_dir(),
            screen_recordings_dir(),
        ]);
        Self::new_with_opener(
            AudioProfile::from_optimization(optimization),
            outputs,
            open_jack_sink,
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
