use super::audio_profile::AudioProfile;
use super::audio_stream_lifecycle::{AudioStreamShutdownError, AudioStreamShutdownReport};
use super::cpal_audio_output::build_cpal_stream;
use super::cpal_audio_output::AudioSourceExecutionMode;
use super::cpal_audio_output::BuiltAudioStream;
use super::cpal_audio_output::EngineSourceOptions;
use super::{AudioSink, MixTapState};
use crate::audio::default_pi_instruments;
use crate::audio_priority::qualify_callback_scheduler;
use crate::audio_route::RouteOpenError;
use crate::audio_stream_health::AudioStreamHealth;
use realtime_engine::synth::{prepare_instruments_config, DEFAULT_AUDIO_SAMPLE_RATE};
#[cfg(test)]
use rodio_engine_source::EngineEventReceiver;
use rodio_engine_source::{
    event_queue, AudioLoadStatusSender, EngineEvent, EngineEventSender, PcmMirrorProducers,
};
use std::sync::Arc;
use std::time::Duration;

pub(super) const CALLBACK_SCHEDULING_STARTUP_TIMEOUT: Duration = Duration::from_millis(250);

pub(crate) struct OpenedAudioSink {
    pub(crate) engine_tx: Option<EngineEventSender>,
    pub(crate) _stream: Option<Box<BuiltAudioStream>>,
    pub(crate) health: AudioStreamHealth,
    #[cfg(test)]
    pub(crate) _test_engine_rx: Option<std::sync::Arc<std::sync::Mutex<EngineEventReceiver>>>,
}

/// Opens the required Jack stream, at startup and on every reopen.
pub(super) type JackStreamOpener = Arc<
    dyn Fn(
            AudioProfile,
            AudioStreamHealth,
            Option<MixTapState>,
            Option<AudioLoadStatusSender>,
            PcmMirrorProducers,
        ) -> Result<OpenedAudioSink, RouteOpenError>
        + Send
        + Sync,
>;

/// The health of the required Jack stream: a stream error on it is terminal and ends in the fault
/// screen. `AudioStreamHealth::optional` would make a lost stream recoverable and let
/// `JackRecoveryController` reopen it instead.
pub(super) fn jack_stream_health() -> AudioStreamHealth {
    AudioStreamHealth::new("Jack".into())
}

pub(super) fn source_execution_mode(profile: AudioProfile) -> AudioSourceExecutionMode {
    #[cfg(not(board_host))]
    if profile.optimization == playback_runtime::AudioOptimization::Capacity {
        return AudioSourceExecutionMode::RoutingTree;
    }
    #[cfg(board_host)]
    let _ = profile;
    AudioSourceExecutionMode::Inline
}

pub(super) fn open_jack_sink(
    profile: AudioProfile,
    health: AudioStreamHealth,
    mix_taps: Option<MixTapState>,
    load_tx: Option<AudioLoadStatusSender>,
    mirror_producers: PcmMirrorProducers,
) -> Result<OpenedAudioSink, RouteOpenError> {
    let (engine_tx, engine_rx) = event_queue();
    let built = build_cpal_stream(
        engine_rx,
        profile,
        AudioSink::Jack,
        EngineSourceOptions {
            mix_taps,
            load_tx,
            mirror_producers,
        },
        health.clone(),
        source_execution_mode(profile),
    )?;
    if let Err(error) = built.play() {
        if let Err(status) = built.teardown() {
            return Err(super::cpal_audio_output::map_shutdown_error(status));
        }
        return Err(super::cpal_audio_output::map_play_stream_error(error));
    }
    let scheduler = built.scheduler.clone();
    let built = qualify_jack_or_teardown(&scheduler, built, |built| built.teardown())?;
    engine_tx
        .send(EngineEvent::SetPreparedInstruments {
            generation: 0,
            config: prepare_instruments_config(default_pi_instruments(), DEFAULT_AUDIO_SAMPLE_RATE),
        })
        .map_err(|error| RouteOpenError::Fault(error.to_string()))?;
    Ok(OpenedAudioSink {
        engine_tx: Some(engine_tx),
        _stream: Some(Box::new(built)),
        health,
        #[cfg(test)]
        _test_engine_rx: None,
    })
}

fn qualify_jack_or_teardown<T>(
    scheduler: &crate::audio_priority::CallbackSchedulingHandle,
    built: T,
    teardown: impl FnOnce(T) -> Result<AudioStreamShutdownReport, AudioStreamShutdownError>,
) -> Result<T, RouteOpenError> {
    if let Err(error) =
        qualify_callback_scheduler("Jack", scheduler, CALLBACK_SCHEDULING_STARTUP_TIMEOUT)
    {
        if let Err(status) = teardown(built) {
            return Err(RouteOpenError::Fault(format!(
                "{error}; audio worker teardown failed: {status:?}"
            )));
        }
        return Err(RouteOpenError::Fault(error));
    }
    Ok(built)
}

pub(super) fn recordings_dir() -> std::path::PathBuf {
    crate::main_paths::default_recordings_dir()
}

pub(super) fn screen_recordings_dir() -> std::path::PathBuf {
    crate::main_paths::default_screen_recordings_dir()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_priority::CallbackSchedulingHandle;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn jack_timeout_tears_down_built_stream_and_workers_before_faulting() {
        let scheduler = CallbackSchedulingHandle::new_jack();
        let stream_dropped = Arc::new(AtomicBool::new(false));
        let workers_joined = Arc::new(AtomicUsize::new(0));
        let dropped = stream_dropped.clone();
        let joined = workers_joined.clone();
        let result = qualify_jack_or_teardown(&scheduler, (), move |_| {
            dropped.store(true, Ordering::Release);
            joined.store(2, Ordering::Release);
            Ok(AudioStreamShutdownReport {
                joined_workers: 2,
                retirement_error: None,
            })
        });

        assert!(
            matches!(result, Err(RouteOpenError::Fault(error)) if error.contains("stage=timeout"))
        );
        assert!(stream_dropped.load(Ordering::Acquire));
        assert_eq!(workers_joined.load(Ordering::Acquire), 2);
    }
}
