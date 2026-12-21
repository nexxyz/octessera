use super::super::audio_profile::AudioProfile;
use super::super::audio_stream_lifecycle::{AudioStreamBuildError, AudioStreamLifecycle};
use super::super::cpal_audio_callback::{
    fill_mirror_callback_with_scheduler, fill_unless_panicked, MirrorCallbackSource,
};
use super::super::output_underrun::count_mirror_underrun;
use super::super::AudioSink;
use super::{
    callback_scheduler_for_sink, map_build_stream_error, map_shutdown_error, BuiltAudioStream,
};
use crate::audio_stream_health::AudioStreamHealth;
use cpal::traits::DeviceTrait;
use cpal::{BufferSize, SampleFormat, StreamConfig, StreamError};
use rodio_engine_source::PcmMirrorConsumer;

pub(crate) fn build_cpal_mirror_stream(
    profile: AudioProfile,
    sink: AudioSink,
    consumer: PcmMirrorConsumer,
    stream_health: AudioStreamHealth,
) -> Result<BuiltAudioStream, crate::audio_route::RouteOpenError> {
    let (device, sample_format, mut config) = super::select_output_stream(sink)?;
    config.buffer_size = BufferSize::Fixed(profile.output_buffer_frames);
    match sample_format {
        SampleFormat::F32 => {
            build_mirror_stream::<f32>(&device, &config, consumer, sink, stream_health)
        }
        SampleFormat::I16 => {
            build_mirror_stream::<i16>(&device, &config, consumer, sink, stream_health)
        }
        SampleFormat::U16 => {
            build_mirror_stream::<u16>(&device, &config, consumer, sink, stream_health)
        }
        format => Err(crate::audio_route::RouteOpenError::Unsupported(format!(
            "unsupported audio sample format: {format:?}"
        ))),
    }
}

fn build_mirror_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    consumer: PcmMirrorConsumer,
    sink: AudioSink,
    stream_health: AudioStreamHealth,
) -> Result<BuiltAudioStream, crate::audio_route::RouteOpenError>
where
    T: cpal::Sample + cpal::SizedSample + cpal::FromSample<f32>,
{
    let scheduler = callback_scheduler_for_sink(sink);
    let callback_scheduler = scheduler.clone();
    let mut callback_source = MirrorCallbackSource::new(consumer);
    let callback_health = stream_health.clone();
    let mut callback_panicked = false;
    let stream = device.build_output_stream(
        config,
        move |data: &mut [T], _| {
            fill_unless_panicked(data, &mut callback_panicked, &callback_health, |data| {
                fill_mirror_callback_with_scheduler(
                    data,
                    &mut callback_source,
                    &callback_scheduler,
                );
            });
        },
        move |error| match error {
            StreamError::OutputUnderrun => count_mirror_underrun(),
            error => stream_health.log(error),
        },
        None,
    );
    let lifecycle = AudioStreamLifecycle::from_build_result(stream, None, None).map_err(
        |error| match error {
            AudioStreamBuildError::Stream(error) => map_build_stream_error(error),
            AudioStreamBuildError::Shutdown(status) => map_shutdown_error(status),
        },
    )?;
    Ok(BuiltAudioStream {
        lifecycle,
        scheduler,
    })
}
