//! This vendored CPAL source was modified by Octessera to construct only the
//! approved exact output PCM names without ALSA hint enumeration.

extern crate alsa;
extern crate libc;

use self::alsa::poll::Descriptors;
use crate::traits::{DeviceTrait, HostTrait, StreamTrait};
use crate::{
    BackendSpecificError, BufferSize, BuildStreamError, ChannelCount, Data,
    DefaultStreamConfigError, DeviceNameError, DevicesError, InputCallbackInfo, OutputCallbackInfo,
    PauseStreamError, PlayStreamError, SampleFormat, SampleRate, StreamConfig, StreamError,
    SupportedBufferSize, SupportedStreamConfig, SupportedStreamConfigRange,
    SupportedStreamConfigsError,
};
use std::cmp;
use std::convert::TryInto;
use std::io::{self, ErrorKind};
use std::sync::{Arc, Mutex, Once};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use std::vec::IntoIter as VecIntoIter;

pub use self::enumerate::{default_input_device, default_output_device, Devices};

pub type SupportedInputConfigs = VecIntoIter<SupportedStreamConfigRange>;
pub type SupportedOutputConfigs = VecIntoIter<SupportedStreamConfigRange>;

mod enumerate;

/// The default linux, dragonfly, freebsd and netbsd host type.
#[derive(Debug)]
pub struct Host;

impl Host {
    pub fn new() -> Result<Self, crate::HostUnavailable> {
        Ok(Host)
    }
}

impl HostTrait for Host {
    type Devices = Devices;
    type Device = Device;

    fn is_available() -> bool {
        // Assume ALSA is always available on linux/dragonfly/freebsd/netbsd.
        true
    }

    fn devices(&self) -> Result<Self::Devices, DevicesError> {
        Devices::new()
    }

    fn default_input_device(&self) -> Option<Self::Device> {
        default_input_device()
    }

    fn default_output_device(&self) -> Option<Self::Device> {
        default_output_device()
    }
}

impl DeviceTrait for Device {
    type SupportedInputConfigs = SupportedInputConfigs;
    type SupportedOutputConfigs = SupportedOutputConfigs;
    type Stream = Stream;

    fn name(&self) -> Result<String, DeviceNameError> {
        Device::name(self)
    }

    fn supported_input_configs(
        &self,
    ) -> Result<Self::SupportedInputConfigs, SupportedStreamConfigsError> {
        Device::supported_input_configs(self)
    }

    fn supported_output_configs(
        &self,
    ) -> Result<Self::SupportedOutputConfigs, SupportedStreamConfigsError> {
        Device::supported_output_configs(self)
    }

    fn default_input_config(&self) -> Result<SupportedStreamConfig, DefaultStreamConfigError> {
        Device::default_input_config(self)
    }

    fn default_output_config(&self) -> Result<SupportedStreamConfig, DefaultStreamConfigError> {
        Device::default_output_config(self)
    }

    fn build_input_stream_raw<D, E>(
        &self,
        conf: &StreamConfig,
        sample_format: SampleFormat,
        data_callback: D,
        error_callback: E,
        timeout: Option<Duration>,
    ) -> Result<Self::Stream, BuildStreamError>
    where
        D: FnMut(&Data, &InputCallbackInfo) + Send + 'static,
        E: FnMut(StreamError) + Send + 'static,
    {
        let stream_inner =
            self.build_stream_inner(conf, sample_format, alsa::Direction::Capture)?;
        let stream = Stream::new_input(
            Arc::new(stream_inner),
            data_callback,
            error_callback,
            timeout,
        )?;
        Ok(stream)
    }

    fn build_output_stream_raw<D, E>(
        &self,
        conf: &StreamConfig,
        sample_format: SampleFormat,
        data_callback: D,
        error_callback: E,
        timeout: Option<Duration>,
    ) -> Result<Self::Stream, BuildStreamError>
    where
        D: FnMut(&mut Data, &OutputCallbackInfo) + Send + 'static,
        E: FnMut(StreamError) + Send + 'static,
    {
        let stream_inner =
            self.build_stream_inner(conf, sample_format, alsa::Direction::Playback)?;
        let stream = Stream::new_output(
            Arc::new(stream_inner),
            data_callback,
            error_callback,
            timeout,
        )?;
        Ok(stream)
    }
}

struct TriggerSender(libc::c_int);

struct TriggerReceiver(libc::c_int);

impl TriggerSender {
    fn wakeup(&self) -> io::Result<()> {
        self.wakeup_with(|fd, buffer, length| {
            let ret = unsafe { libc::write(fd, buffer as *const _, length) };
            if ret == -1 {
                Err(io::Error::last_os_error())
            } else {
                Ok(ret as usize)
            }
        })
    }

    fn wakeup_with<W>(&self, mut write: W) -> io::Result<()>
    where
        W: FnMut(libc::c_int, *const u8, usize) -> io::Result<usize>,
    {
        let buf = 1u64;
        let length = std::mem::size_of::<u64>();
        loop {
            match write(self.0, &buf as *const u64 as *const u8, length) {
                Ok(written) if written == length => return Ok(()),
                Ok(_) => {
                    return Err(io::Error::new(
                        ErrorKind::WriteZero,
                        "ALSA trigger pipe accepted an incomplete wakeup",
                    ));
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {
                    thread::yield_now();
                }
                Err(error) => return Err(error),
            }
        }
    }
}

impl TriggerReceiver {
    fn clear_pipe(&self) -> io::Result<()> {
        let mut out = 0u64;
        let ret = unsafe { libc::read(self.0, &mut out as *mut u64 as *mut _, 8) };
        match ret {
            8 => Ok(()),
            -1 => Err(io::Error::last_os_error()),
            _ => Err(io::Error::new(
                ErrorKind::UnexpectedEof,
                "ALSA trigger pipe returned an incomplete wakeup",
            )),
        }
    }
}

fn ignore_sigpipe() {
    static IGNORE_SIGPIPE: Once = Once::new();
    IGNORE_SIGPIPE.call_once(|| unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    });
}

fn trigger() -> io::Result<(TriggerSender, TriggerReceiver)> {
    ignore_sigpipe();
    let mut fds = [0, 0];
    match unsafe { libc::pipe(fds.as_mut_ptr()) } {
        0 => Ok((TriggerSender(fds[1]), TriggerReceiver(fds[0]))),
        _ => Err(io::Error::last_os_error()),
    }
}

impl Drop for TriggerSender {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.0);
        }
    }
}

impl Drop for TriggerReceiver {
    fn drop(&mut self) {
        unsafe {
            libc::close(self.0);
        }
    }
}

#[derive(Default)]
struct DeviceHandles {
    playback: Option<alsa::PCM>,
    capture: Option<alsa::PCM>,
}

impl DeviceHandles {
    /// Create `DeviceHandles` for `name` and try to open a handle for both
    /// directions. Returns `Ok` if either direction is opened successfully.
    fn open(name: &str) -> Result<Self, alsa::Error> {
        let mut handles = Self::default();
        let playback_err = handles.try_open(name, alsa::Direction::Playback).err();
        let capture_err = handles.try_open(name, alsa::Direction::Capture).err();
        if let Some(err) = capture_err.and(playback_err) {
            Err(err)
        } else {
            Ok(handles)
        }
    }

    /// Get a mutable reference to the `Option` for a specific `stream_type`.
    /// If the `Option` is `None`, the `alsa::PCM` will be opened and placed in
    /// the `Option` before returning. If `handle_mut()` returns `Ok` the contained
    /// `Option` is guaranteed to be `Some(..)`.
    fn try_open(
        &mut self,
        name: &str,
        stream_type: alsa::Direction,
    ) -> Result<&mut Option<alsa::PCM>, alsa::Error> {
        let handle = match stream_type {
            alsa::Direction::Playback => &mut self.playback,
            alsa::Direction::Capture => &mut self.capture,
        };

        if handle.is_none() {
            *handle = Some(alsa::pcm::PCM::new(name, stream_type, true)?);
        }

        Ok(handle)
    }

    /// Get a mutable reference to the `alsa::PCM` handle for a specific `stream_type`.
    /// If the handle is not yet opened, it will be opened and stored in `self`.
    fn get_mut(
        &mut self,
        name: &str,
        stream_type: alsa::Direction,
    ) -> Result<&mut alsa::PCM, alsa::Error> {
        Ok(self.try_open(name, stream_type)?.as_mut().unwrap())
    }

    /// Take ownership of the `alsa::PCM` handle for a specific `stream_type`.
    /// If the handle is not yet opened, it will be opened and returned.
    fn take(&mut self, name: &str, stream_type: alsa::Direction) -> Result<alsa::PCM, alsa::Error> {
        Ok(self.try_open(name, stream_type)?.take().unwrap())
    }
}

#[derive(Clone)]
pub struct Device {
    name: String,
    handles: Arc<Mutex<DeviceHandles>>,
    reports_output_underruns: bool,
}

pub(crate) fn exact_output_device(name: &str) -> Result<Device, DevicesError> {
    Ok(Device {
        name: name.to_owned(),
        handles: Arc::new(Mutex::new(DeviceHandles::default())),
        reports_output_underruns: true,
    })
}

impl Device {
    fn build_stream_inner(
        &self,
        conf: &StreamConfig,
        sample_format: SampleFormat,
        stream_type: alsa::Direction,
    ) -> Result<StreamInner, BuildStreamError> {
        let handle_result = self
            .handles
            .lock()
            .unwrap()
            .take(&self.name, stream_type)
            .map_err(|e| (e, e.errno()));

        let handle = match handle_result {
            Err((_, libc::EBUSY)) => return Err(BuildStreamError::DeviceBusy),
            Err((_, libc::EINVAL)) => return Err(BuildStreamError::InvalidArgument),
            Err((e, _)) => return Err(e.into()),
            Ok(handle) => handle,
        };
        let can_pause = set_hw_params_from_format(&handle, conf, sample_format)?;
        let period_len = set_sw_params_from_format(&handle, conf, stream_type)?;

        handle.prepare()?;

        let num_descriptors = handle.count();
        if num_descriptors == 0 {
            let description = "poll descriptor count for stream was 0".to_string();
            let err = BackendSpecificError { description };
            return Err(err.into());
        }

        // Check to see if we can retrieve valid timestamps from the device.
        // Related: https://bugs.freedesktop.org/show_bug.cgi?id=88503
        let ts = handle.status()?.get_htstamp();
        let creation_instant = match (ts.tv_sec, ts.tv_nsec) {
            (0, 0) => Some(std::time::Instant::now()),
            _ => None,
        };

        if let alsa::Direction::Capture = stream_type {
            handle.start()?;
        }

        let stream_inner = StreamInner {
            channel: handle,
            sample_format,
            num_descriptors,
            conf: conf.clone(),
            period_len,
            direction: match stream_type {
                alsa::Direction::Capture => StreamType::Input,
                alsa::Direction::Playback => StreamType::Output,
            },
            can_pause,
            creation_instant,
            reports_output_underruns: self.reports_output_underruns,
        };

        Ok(stream_inner)
    }

    #[inline]
    fn name(&self) -> Result<String, DeviceNameError> {
        Ok(self.name.clone())
    }

    fn supported_configs(
        &self,
        stream_t: alsa::Direction,
    ) -> Result<VecIntoIter<SupportedStreamConfigRange>, SupportedStreamConfigsError> {
        let mut guard = self.handles.lock().unwrap();
        let handle_result = guard
            .get_mut(&self.name, stream_t)
            .map_err(|e| (e, e.errno()));

        let handle = match handle_result {
            Err((_, libc::ENOENT | libc::ENODEV)) => {
                return Err(SupportedStreamConfigsError::DeviceNotAvailable)
            }
            Err((_, libc::EBUSY)) => return Err(SupportedStreamConfigsError::DeviceBusy),
            Err((_, libc::EINVAL)) => return Err(SupportedStreamConfigsError::InvalidArgument),
            Err((e, _)) => return Err(e.into()),
            Ok(handle) => handle,
        };

        let hw_params = alsa::pcm::HwParams::any(handle)?;

        // TODO: check endianness
        const FORMATS: [(SampleFormat, alsa::pcm::Format); 8] = [
            (SampleFormat::I8, alsa::pcm::Format::S8),
            (SampleFormat::U8, alsa::pcm::Format::U8),
            (SampleFormat::I16, alsa::pcm::Format::S16LE),
            //SND_PCM_FORMAT_S16_BE,
            (SampleFormat::U16, alsa::pcm::Format::U16LE),
            //SND_PCM_FORMAT_U16_BE,
            //SND_PCM_FORMAT_S24_LE,
            //SND_PCM_FORMAT_S24_BE,
            //SND_PCM_FORMAT_U24_LE,
            //SND_PCM_FORMAT_U24_BE,
            (SampleFormat::I32, alsa::pcm::Format::S32LE),
            //SND_PCM_FORMAT_S32_BE,
            (SampleFormat::U32, alsa::pcm::Format::U32LE),
            //SND_PCM_FORMAT_U32_BE,
            (SampleFormat::F32, alsa::pcm::Format::FloatLE),
            //SND_PCM_FORMAT_FLOAT_BE,
            (SampleFormat::F64, alsa::pcm::Format::Float64LE),
            //SND_PCM_FORMAT_FLOAT64_BE,
            //SND_PCM_FORMAT_IEC958_SUBFRAME_LE,
            //SND_PCM_FORMAT_IEC958_SUBFRAME_BE,
            //SND_PCM_FORMAT_MU_LAW,
            //SND_PCM_FORMAT_A_LAW,
            //SND_PCM_FORMAT_IMA_ADPCM,
            //SND_PCM_FORMAT_MPEG,
            //SND_PCM_FORMAT_GSM,
            //SND_PCM_FORMAT_SPECIAL,
            //SND_PCM_FORMAT_S24_3LE,
            //SND_PCM_FORMAT_S24_3BE,
            //SND_PCM_FORMAT_U24_3LE,
            //SND_PCM_FORMAT_U24_3BE,
            //SND_PCM_FORMAT_S20_3LE,
            //SND_PCM_FORMAT_S20_3BE,
            //SND_PCM_FORMAT_U20_3LE,
            //SND_PCM_FORMAT_U20_3BE,
            //SND_PCM_FORMAT_S18_3LE,
            //SND_PCM_FORMAT_S18_3BE,
            //SND_PCM_FORMAT_U18_3LE,
            //SND_PCM_FORMAT_U18_3BE,
        ];

        let mut supported_formats = Vec::new();
        for &(sample_format, alsa_format) in FORMATS.iter() {
            if hw_params.test_format(alsa_format).is_ok() {
                supported_formats.push(sample_format);
            }
        }

        let min_rate = hw_params.get_rate_min()?;
        let max_rate = hw_params.get_rate_max()?;

        let sample_rates = if min_rate == max_rate || hw_params.test_rate(min_rate + 1).is_ok() {
            vec![(min_rate, max_rate)]
        } else {
            const RATES: [libc::c_uint; 13] = [
                5512, 8000, 11025, 16000, 22050, 32000, 44100, 48000, 64000, 88200, 96000, 176400,
                192000,
            ];

            let mut rates = Vec::new();
            for &rate in RATES.iter() {
                if hw_params.test_rate(rate).is_ok() {
                    rates.push((rate, rate));
                }
            }

            if rates.is_empty() {
                vec![(min_rate, max_rate)]
            } else {
                rates
            }
        };

        let min_channels = hw_params.get_channels_min()?;
        let max_channels = hw_params.get_channels_max()?;

        let max_channels = cmp::min(max_channels, 32); // TODO: limiting to 32 channels or too much stuff is returned
        let supported_channels = (min_channels..max_channels + 1)
            .filter_map(|num| {
                if hw_params.test_channels(num).is_ok() {
                    Some(num as ChannelCount)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();

        let min_buffer_size = hw_params.get_buffer_size_min()?;
        let max_buffer_size = hw_params.get_buffer_size_max()?;

        let buffer_size_range = SupportedBufferSize::Range {
            min: min_buffer_size as u32,
            max: max_buffer_size as u32,
        };

        let mut output = Vec::with_capacity(
            supported_formats.len() * supported_channels.len() * sample_rates.len(),
        );
        for &sample_format in supported_formats.iter() {
            for &channels in supported_channels.iter() {
                for &(min_rate, max_rate) in sample_rates.iter() {
                    output.push(SupportedStreamConfigRange {
                        channels,
                        min_sample_rate: SampleRate(min_rate),
                        max_sample_rate: SampleRate(max_rate),
                        buffer_size: buffer_size_range,
                        sample_format,
                    });
                }
            }
        }

        Ok(output.into_iter())
    }

    fn supported_input_configs(
        &self,
    ) -> Result<SupportedInputConfigs, SupportedStreamConfigsError> {
        self.supported_configs(alsa::Direction::Capture)
    }

    fn supported_output_configs(
        &self,
    ) -> Result<SupportedOutputConfigs, SupportedStreamConfigsError> {
        self.supported_configs(alsa::Direction::Playback)
    }

    // ALSA does not offer default stream formats, so instead we compare all supported formats by
    // the `SupportedStreamConfigRange::cmp_default_heuristics` order and select the greatest.
    fn default_config(
        &self,
        stream_t: alsa::Direction,
    ) -> Result<SupportedStreamConfig, DefaultStreamConfigError> {
        let mut formats: Vec<_> = {
            match self.supported_configs(stream_t) {
                Err(SupportedStreamConfigsError::DeviceNotAvailable) => {
                    return Err(DefaultStreamConfigError::DeviceNotAvailable);
                }
                Err(SupportedStreamConfigsError::DeviceBusy) => {
                    return Err(DefaultStreamConfigError::DeviceBusy);
                }
                Err(SupportedStreamConfigsError::InvalidArgument) => {
                    // this happens sometimes when querying for input and output capabilities, but
                    // the device supports only one
                    return Err(DefaultStreamConfigError::StreamTypeNotSupported);
                }
                Err(SupportedStreamConfigsError::BackendSpecific { err }) => {
                    return Err(err.into());
                }
                Ok(fmts) => fmts.collect(),
            }
        };

        formats.sort_by(|a, b| a.cmp_default_heuristics(b));

        match formats.into_iter().last() {
            Some(f) => {
                let min_r = f.min_sample_rate;
                let max_r = f.max_sample_rate;
                let mut format = f.with_max_sample_rate();
                const HZ_44100: SampleRate = SampleRate(44_100);
                if min_r <= HZ_44100 && HZ_44100 <= max_r {
                    format.sample_rate = HZ_44100;
                }
                Ok(format)
            }
            None => Err(DefaultStreamConfigError::StreamTypeNotSupported),
        }
    }

    fn default_input_config(&self) -> Result<SupportedStreamConfig, DefaultStreamConfigError> {
        self.default_config(alsa::Direction::Capture)
    }

    fn default_output_config(&self) -> Result<SupportedStreamConfig, DefaultStreamConfigError> {
        self.default_config(alsa::Direction::Playback)
    }
}

struct StreamInner {
    // The ALSA channel.
    channel: alsa::pcm::PCM,

    // When converting between file descriptors and `snd_pcm_t`, this is the number of
    // file descriptors that this `snd_pcm_t` uses.
    num_descriptors: usize,

    // Format of the samples.
    sample_format: SampleFormat,

    // The configuration used to open this stream.
    conf: StreamConfig,

    // Minimum number of samples to put in the buffer.
    period_len: usize,

    // Direction of the underlying ALSA stream.
    direction: StreamType,

    #[allow(dead_code)]
    // Whether or not the hardware supports pausing the stream.
    // TODO: We need an API to expose this. See #197, #284.
    can_pause: bool,

    // In the case that the device does not return valid timestamps via `get_htstamp`, this field
    // will be `Some` and will contain an `Instant` representing the moment the stream was created.
    //
    // If this field is `Some`, then the stream will use the duration since this instant as a
    // source for timestamps.
    //
    // If this field is `None` then the elapsed duration between `get_trigger_htstamp` and
    // `get_htstamp` is used.
    creation_instant: Option<std::time::Instant>,

    // Whether the error callback hears of each output xrun this stream recovers; only exact PCMs.
    reports_output_underruns: bool,
}

// Assume that the ALSA library is built with thread safe option.
unsafe impl Sync for StreamInner {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StreamType {
    Input,
    Output,
}

#[derive(Debug, Eq, PartialEq)]
enum PollErrorFlow {
    Continue,
    Error(AlsaErrorClass),
    XRun,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AlsaErrorClass {
    Disconnected,
    Busy,
    Unsupported,
    Fault,
}

fn classify_alsa_errno(errno: libc::c_int) -> AlsaErrorClass {
    match errno {
        libc::ENOENT | libc::ENODEV => AlsaErrorClass::Disconnected,
        libc::EBUSY => AlsaErrorClass::Busy,
        libc::EINVAL => AlsaErrorClass::Unsupported,
        _ => AlsaErrorClass::Fault,
    }
}

#[derive(Debug, Eq, PartialEq)]
enum WriteAttempt {
    Complete,
    RecoverUnderrun,
    Stop(AlsaErrorClass),
}

fn classify_write_attempt(
    available_frames: usize,
    result: Result<usize, libc::c_int>,
) -> WriteAttempt {
    match result {
        Ok(frames) if frames == available_frames => WriteAttempt::Complete,
        Ok(_) => WriteAttempt::Stop(AlsaErrorClass::Fault),
        Err(libc::EPIPE) => WriteAttempt::RecoverUnderrun,
        Err(errno) => WriteAttempt::Stop(classify_alsa_errno(errno)),
    }
}

#[derive(Debug)]
enum AlsaStreamError {
    Alsa(alsa::Error),
    Unsupported(String),
    Classified {
        class: AlsaErrorClass,
        description: String,
    },
    Backend(BackendSpecificError),
}

fn build_stream_error(class: AlsaErrorClass, description: String) -> BuildStreamError {
    match class {
        AlsaErrorClass::Disconnected => BuildStreamError::DeviceNotAvailable,
        AlsaErrorClass::Busy => BuildStreamError::DeviceBusy,
        AlsaErrorClass::Unsupported => BuildStreamError::InvalidArgument,
        AlsaErrorClass::Fault => BackendSpecificError { description }.into(),
    }
}

fn stream_error(class: AlsaErrorClass, description: String) -> StreamError {
    match class {
        AlsaErrorClass::Disconnected => StreamError::DeviceNotAvailable,
        AlsaErrorClass::Busy => StreamError::DeviceBusy,
        AlsaErrorClass::Unsupported => StreamError::Unsupported(description),
        AlsaErrorClass::Fault => StreamError::Fault(description),
    }
}

impl From<AlsaStreamError> for BuildStreamError {
    fn from(error: AlsaStreamError) -> Self {
        match error {
            AlsaStreamError::Backend(error) => error.into(),
            AlsaStreamError::Unsupported(_) => BuildStreamError::StreamConfigNotSupported,
            AlsaStreamError::Classified { class, description } => {
                build_stream_error(class, description)
            }
            AlsaStreamError::Alsa(error) => {
                let class = classify_alsa_errno(error.errno());
                build_stream_error(class, error.to_string())
            }
        }
    }
}

impl From<alsa::Error> for AlsaStreamError {
    fn from(error: alsa::Error) -> Self {
        Self::Alsa(error)
    }
}

impl From<BackendSpecificError> for AlsaStreamError {
    fn from(error: BackendSpecificError) -> Self {
        Self::Backend(error)
    }
}

impl From<AlsaStreamError> for StreamError {
    fn from(error: AlsaStreamError) -> Self {
        match error {
            AlsaStreamError::Backend(error) => error.into(),
            AlsaStreamError::Unsupported(description) => StreamError::Unsupported(description),
            AlsaStreamError::Classified { class, description } => stream_error(class, description),
            AlsaStreamError::Alsa(error) => {
                let class = classify_alsa_errno(error.errno());
                stream_error(class, error.to_string())
            }
        }
    }
}

fn classify_poll_error(
    revents: alsa::poll::Flags,
    state: alsa::pcm::State,
    avail_errno: Option<libc::c_int>,
) -> PollErrorFlow {
    if !revents.contains(alsa::poll::Flags::ERR) {
        PollErrorFlow::Continue
    } else if state == alsa::pcm::State::Disconnected
        || avail_errno
            .map(|errno| matches!(classify_alsa_errno(errno), AlsaErrorClass::Disconnected))
            .unwrap_or(false)
    {
        PollErrorFlow::Error(AlsaErrorClass::Disconnected)
    } else if state == alsa::pcm::State::Suspended {
        PollErrorFlow::Error(AlsaErrorClass::Fault)
    } else if state == alsa::pcm::State::XRun || avail_errno == Some(libc::EPIPE) {
        PollErrorFlow::XRun
    } else if let Some(errno) = avail_errno {
        PollErrorFlow::Error(classify_alsa_errno(errno))
    } else {
        PollErrorFlow::Continue
    }
}

fn stream_type_from_revents(revents: alsa::poll::Flags) -> Option<StreamType> {
    if revents.contains(alsa::poll::Flags::OUT) {
        Some(StreamType::Output)
    } else if revents.contains(alsa::poll::Flags::IN) {
        Some(StreamType::Input)
    } else {
        None
    }
}

pub struct Stream {
    /// The high-priority audio processing thread calling callbacks.
    /// Option used for moving out in destructor.
    thread: Option<JoinHandle<()>>,

    /// Handle to the underlying stream for playback controls.
    inner: Arc<StreamInner>,

    /// Used to signal to stop processing.
    trigger: TriggerSender,
}

struct StreamWorkerContext {
    descriptors: Vec<libc::pollfd>,
    buffer: Vec<u8>,
    poll_timeout: i32,
}

impl StreamWorkerContext {
    fn new(poll_timeout: &Option<Duration>) -> Self {
        let poll_timeout: i32 = if let Some(d) = poll_timeout {
            d.as_millis().try_into().unwrap()
        } else {
            -1
        };

        Self {
            descriptors: Vec::new(),
            buffer: Vec::new(),
            poll_timeout,
        }
    }
}

fn input_stream_worker(
    rx: TriggerReceiver,
    stream: &StreamInner,
    data_callback: &mut (dyn FnMut(&Data, &InputCallbackInfo) + Send + 'static),
    error_callback: &mut (dyn FnMut(StreamError) + Send + 'static),
    timeout: Option<Duration>,
) {
    let mut ctxt = StreamWorkerContext::new(&timeout);
    loop {
        let flow = match poll_descriptors_and_prepare_buffer(&rx, stream, &mut ctxt) {
            Ok(flow) => flow,
            Err(error) => {
                error_callback(error.into());
                return;
            }
        };

        match flow {
            PollDescriptorsFlow::Continue => {
                continue;
            }
            PollDescriptorsFlow::XRun => {
                if let Err(err) = recover_xrun(stream) {
                    error_callback(err.into());
                    return;
                }
                continue;
            }
            PollDescriptorsFlow::Return => return,
            PollDescriptorsFlow::Ready {
                status,
                avail_frames: _,
                delay_frames,
                stream_type,
            } => {
                if stream_type != StreamType::Input {
                    error_callback(StreamError::Fault(
                        "polling descriptors indicated output for an input stream".to_string(),
                    ));
                    return;
                }
                if let Err(err) = process_input(
                    stream,
                    &mut ctxt.buffer,
                    status,
                    delay_frames,
                    data_callback,
                ) {
                    error_callback(err.into());
                    return;
                }
            }
        }
    }
}

fn output_stream_worker(
    rx: TriggerReceiver,
    stream: &StreamInner,
    data_callback: &mut (dyn FnMut(&mut Data, &OutputCallbackInfo) + Send + 'static),
    error_callback: &mut (dyn FnMut(StreamError) + Send + 'static),
    timeout: Option<Duration>,
) {
    let mut ctxt = StreamWorkerContext::new(&timeout);
    loop {
        let flow = match poll_descriptors_and_prepare_buffer(&rx, stream, &mut ctxt) {
            Ok(flow) => flow,
            Err(error) => {
                error_callback(error.into());
                return;
            }
        };

        match flow {
            PollDescriptorsFlow::Continue => continue,
            PollDescriptorsFlow::XRun => {
                if let Err(err) = recover_xrun(stream) {
                    error_callback(err.into());
                    return;
                }
                if stream.reports_output_underruns {
                    error_callback(StreamError::OutputUnderrun);
                }
                continue;
            }
            PollDescriptorsFlow::Return => return,
            PollDescriptorsFlow::Ready {
                status,
                avail_frames,
                delay_frames,
                stream_type,
            } => {
                if stream_type != StreamType::Output {
                    error_callback(StreamError::Fault(
                        "polling descriptors indicated input for an output stream".to_string(),
                    ));
                    return;
                }
                match process_output(
                    stream,
                    &mut ctxt.buffer,
                    status,
                    avail_frames,
                    delay_frames,
                    data_callback,
                ) {
                    Ok(true) if stream.reports_output_underruns => {
                        error_callback(StreamError::OutputUnderrun)
                    }
                    Ok(_) => {}
                    Err(err) => {
                        error_callback(err.into());
                        return;
                    }
                }
            }
        }
    }
}

enum PollDescriptorsFlow {
    Continue,
    Return,
    Ready {
        stream_type: StreamType,
        status: alsa::pcm::Status,
        avail_frames: usize,
        delay_frames: usize,
    },
    XRun,
}

#[derive(Debug, Eq, PartialEq)]
enum XrunRecoveryAction {
    Prepare,
    PrepareAndStart,
}

fn xrun_recovery_action(direction: StreamType) -> XrunRecoveryAction {
    match direction {
        StreamType::Input => XrunRecoveryAction::PrepareAndStart,
        StreamType::Output => XrunRecoveryAction::Prepare,
    }
}

fn recover_xrun_with<P, S, E>(direction: StreamType, mut prepare: P, mut start: S) -> Result<(), E>
where
    P: FnMut() -> Result<(), E>,
    S: FnMut() -> Result<(), E>,
{
    prepare()?;
    if xrun_recovery_action(direction) == XrunRecoveryAction::PrepareAndStart {
        start()?;
    }
    Ok(())
}

fn recover_xrun(stream: &StreamInner) -> Result<(), alsa::Error> {
    recover_xrun_with(
        stream.direction,
        || stream.channel.prepare(),
        || stream.channel.start(),
    )
}

// This block is shared between both input and output stream worker functions.
fn poll_descriptors_and_prepare_buffer(
    rx: &TriggerReceiver,
    stream: &StreamInner,
    ctxt: &mut StreamWorkerContext,
) -> Result<PollDescriptorsFlow, AlsaStreamError> {
    let StreamWorkerContext {
        ref mut descriptors,
        ref mut buffer,
        ref poll_timeout,
    } = *ctxt;

    descriptors.clear();

    // Add the self-pipe for signaling termination.
    descriptors.push(libc::pollfd {
        fd: rx.0,
        events: libc::POLLIN,
        revents: 0,
    });

    // Add ALSA polling fds.
    let len = descriptors.len();
    descriptors.resize(
        stream.num_descriptors + len,
        libc::pollfd {
            fd: 0,
            events: 0,
            revents: 0,
        },
    );
    let filled = stream.channel.fill(&mut descriptors[len..])?;
    if filled != stream.num_descriptors {
        return Err(AlsaStreamError::Classified {
            class: AlsaErrorClass::Fault,
            description: format!(
                "ALSA returned {} poll descriptors, expected {}",
                filled, stream.num_descriptors
            ),
        });
    }

    // Don't timeout, wait forever.
    let res = alsa::poll::poll(descriptors, *poll_timeout)?;
    if res == 0 {
        let description = String::from("`alsa::poll()` spuriously returned");
        return Err(AlsaStreamError::Classified {
            class: AlsaErrorClass::Fault,
            description,
        });
    }

    if descriptors[0].revents != 0 {
        // The stream has been requested to be destroyed.
        let _ = rx.clear_pipe();
        return Ok(PollDescriptorsFlow::Return);
    }

    let revents = stream.channel.revents(&descriptors[1..])?;
    let stream_type = stream_type_from_revents(revents);
    if !revents.contains(alsa::poll::Flags::ERR) && stream_type.is_none() {
        // Nothing to process, poll again
        return Ok(PollDescriptorsFlow::Continue);
    }

    let status = stream.channel.status()?;
    let avail_result = stream.channel.avail();
    if revents.contains(alsa::poll::Flags::ERR) {
        let state = status.get_state();
        match classify_poll_error(
            revents,
            state,
            avail_result.as_ref().err().map(|err| err.errno()),
        ) {
            PollErrorFlow::XRun => return Ok(PollDescriptorsFlow::XRun),
            PollErrorFlow::Error(class) => {
                let description =
                    format!("`alsa::poll()` returned POLLERR with PCM state {state:?}");
                return Err(AlsaStreamError::Classified { class, description });
            }
            PollErrorFlow::Continue => {}
        }
    }
    let avail_frames = match avail_result {
        Err(err) if err.errno() == libc::EPIPE => return Ok(PollDescriptorsFlow::XRun),
        res => res,
    }? as usize;
    let stream_type = match stream_type {
        Some(stream_type) => stream_type,
        None => return Ok(PollDescriptorsFlow::Continue),
    };
    let delay_frames = match status.get_delay() {
        // Buffer underrun. TODO: Notify the user.
        d if d < 0 => 0,
        d => d as usize,
    };
    let available_samples = avail_frames * stream.conf.channels as usize;

    // Only go on if there is at least `stream.period_len` samples.
    if available_samples < stream.period_len {
        return Ok(PollDescriptorsFlow::Continue);
    }

    // Prepare the data buffer.
    let buffer_size = stream.sample_format.sample_size() * available_samples;
    buffer.resize(buffer_size, 0u8);

    Ok(PollDescriptorsFlow::Ready {
        stream_type,
        status,
        avail_frames,
        delay_frames,
    })
}

// Read input data from ALSA and deliver it to the user.
fn process_input(
    stream: &StreamInner,
    buffer: &mut [u8],
    status: alsa::pcm::Status,
    delay_frames: usize,
    data_callback: &mut (dyn FnMut(&Data, &InputCallbackInfo) + Send + 'static),
) -> Result<(), AlsaStreamError> {
    stream.channel.io_bytes().readi(buffer)?;
    let sample_format = stream.sample_format;
    let data = buffer.as_mut_ptr() as *mut ();
    let len = buffer.len() / sample_format.sample_size();
    let data = unsafe { Data::from_parts(data, len, sample_format) };
    let callback = stream_timestamp(&status, stream.creation_instant)?;
    let delay_duration = frames_to_duration(delay_frames, stream.conf.sample_rate);
    let capture = callback
        .sub(delay_duration)
        .ok_or_else(|| AlsaStreamError::Classified {
            class: AlsaErrorClass::Fault,
            description: "capture timestamp precedes StreamInstant representation".to_string(),
        })?;
    let timestamp = crate::InputStreamTimestamp { callback, capture };
    let info = crate::InputCallbackInfo { timestamp };
    data_callback(&data, &info);

    Ok(())
}

// Request data from the user's function and write it via ALSA. Returns whether the write found
// the output underrun and recovered it.
fn process_output(
    stream: &StreamInner,
    buffer: &mut [u8],
    status: alsa::pcm::Status,
    available_frames: usize,
    delay_frames: usize,
    data_callback: &mut (dyn FnMut(&mut Data, &OutputCallbackInfo) + Send + 'static),
) -> Result<bool, AlsaStreamError> {
    {
        // We're now sure that we're ready to write data.
        let sample_format = stream.sample_format;
        let data = buffer.as_mut_ptr() as *mut ();
        let len = buffer.len() / sample_format.sample_size();
        let mut data = unsafe { Data::from_parts(data, len, sample_format) };
        let callback = stream_timestamp(&status, stream.creation_instant)?;
        let delay_duration = frames_to_duration(delay_frames, stream.conf.sample_rate);
        let playback = callback
            .add(delay_duration)
            .ok_or_else(|| AlsaStreamError::Classified {
                class: AlsaErrorClass::Fault,
                description: "playback timestamp exceeds StreamInstant representation".to_string(),
            })?;
        let timestamp = crate::OutputStreamTimestamp { callback, playback };
        let info = crate::OutputCallbackInfo { timestamp };
        data_callback(&mut data, &info);
    }
    match stream.channel.io_bytes().writei(buffer) {
        Err(err) => match classify_write_attempt(available_frames, Err(err.errno())) {
            WriteAttempt::RecoverUnderrun => {
                stream.channel.try_recover(err, false)?;
                Ok(true)
            }
            WriteAttempt::Stop(class) => Err(AlsaStreamError::Classified {
                class,
                description: err.to_string(),
            }),
            WriteAttempt::Complete => Err(AlsaStreamError::Classified {
                class: AlsaErrorClass::Fault,
                description: "ALSA write classification disagreed with the write result"
                    .to_string(),
            }),
        },
        Ok(result) => match classify_write_attempt(available_frames, Ok(result)) {
            WriteAttempt::Complete => Ok(false),
            WriteAttempt::Stop(class) => {
                let description = format!(
                    "unexpected number of frames written: expected {}, \
                     result {} (this should never happen)",
                    available_frames, result,
                );
                Err(AlsaStreamError::Classified { class, description })
            }
            WriteAttempt::RecoverUnderrun => Err(AlsaStreamError::Classified {
                class: AlsaErrorClass::Fault,
                description: "ALSA write classification disagreed with the write result"
                    .to_string(),
            }),
        },
    }
}

// Use the elapsed duration since the start of the stream.
//
// This ensures positive values that are compatible with our `StreamInstant` representation.
fn stream_timestamp(
    status: &alsa::pcm::Status,
    creation_instant: Option<std::time::Instant>,
) -> Result<crate::StreamInstant, AlsaStreamError> {
    match creation_instant {
        None => {
            let trigger_ts = status.get_trigger_htstamp();
            let ts = status.get_htstamp();
            let nanos = timespec_diff_nanos(ts, trigger_ts);
            if nanos < 0 {
                return Err(AlsaStreamError::Classified {
                    class: AlsaErrorClass::Fault,
                    description: format!(
                        "get_htstamp `{}.{}` was earlier than get_trigger_htstamp `{}.{}`",
                        ts.tv_sec, ts.tv_nsec, trigger_ts.tv_sec, trigger_ts.tv_nsec
                    ),
                });
            }
            crate::StreamInstant::from_nanos_i128(nanos).ok_or_else(|| {
                AlsaStreamError::Classified {
                    class: AlsaErrorClass::Fault,
                    description: "ALSA timestamp exceeds StreamInstant representation".to_string(),
                }
            })
        }
        Some(creation) => {
            let now = std::time::Instant::now();
            let duration = now.duration_since(creation);
            crate::StreamInstant::from_nanos_i128(duration.as_nanos() as i128).ok_or_else(|| {
                AlsaStreamError::Classified {
                    class: AlsaErrorClass::Fault,
                    description: "stream duration exceeds StreamInstant representation".to_string(),
                }
            })
        }
    }
}

// Adapted from `timestamp2ns` here:
// https://fossies.org/linux/alsa-lib/test/audio_time.c
fn timespec_to_nanos(ts: libc::timespec) -> i128 {
    ts.tv_sec as i128 * 1_000_000_000 + ts.tv_nsec as i128
}

// Adapted from `timediff` here:
// https://fossies.org/linux/alsa-lib/test/audio_time.c
fn timespec_diff_nanos(a: libc::timespec, b: libc::timespec) -> i128 {
    timespec_to_nanos(a) - timespec_to_nanos(b)
}

// Convert the given duration in frames at the given sample rate to a `std::time::Duration`.
fn frames_to_duration(frames: usize, rate: crate::SampleRate) -> std::time::Duration {
    let secsf = frames as f64 / rate.0 as f64;
    let secs = secsf as u64;
    let nanos = ((secsf - secs as f64) * 1_000_000_000.0) as u32;
    std::time::Duration::new(secs, nanos)
}

impl Stream {
    fn new_input<D, E>(
        inner: Arc<StreamInner>,
        mut data_callback: D,
        mut error_callback: E,
        timeout: Option<Duration>,
    ) -> Result<Stream, BuildStreamError>
    where
        D: FnMut(&Data, &InputCallbackInfo) + Send + 'static,
        E: FnMut(StreamError) + Send + 'static,
    {
        let (tx, rx) = trigger().map_err(|error| BackendSpecificError {
            description: format!("could not create ALSA stream trigger: {error}"),
        })?;
        // Clone the handle for passing into worker thread.
        let stream = inner.clone();
        let thread = thread::Builder::new()
            .name("cpal_alsa_in".to_owned())
            .spawn(move || {
                input_stream_worker(
                    rx,
                    &stream,
                    &mut data_callback,
                    &mut error_callback,
                    timeout,
                );
            })
            .map_err(|error| BackendSpecificError {
                description: format!("could not start ALSA input worker: {error}"),
            })?;
        Ok(Stream {
            thread: Some(thread),
            inner,
            trigger: tx,
        })
    }

    fn new_output<D, E>(
        inner: Arc<StreamInner>,
        mut data_callback: D,
        mut error_callback: E,
        timeout: Option<Duration>,
    ) -> Result<Stream, BuildStreamError>
    where
        D: FnMut(&mut Data, &OutputCallbackInfo) + Send + 'static,
        E: FnMut(StreamError) + Send + 'static,
    {
        let (tx, rx) = trigger().map_err(|error| BackendSpecificError {
            description: format!("could not create ALSA stream trigger: {error}"),
        })?;
        // Clone the handle for passing into worker thread.
        let stream = inner.clone();
        let thread = thread::Builder::new()
            .name("cpal_alsa_out".to_owned())
            .spawn(move || {
                output_stream_worker(
                    rx,
                    &stream,
                    &mut data_callback,
                    &mut error_callback,
                    timeout,
                );
            })
            .map_err(|error| BackendSpecificError {
                description: format!("could not start ALSA output worker: {error}"),
            })?;
        Ok(Stream {
            thread: Some(thread),
            inner,
            trigger: tx,
        })
    }
}

fn stop_worker_with<W>(
    thread: &mut Option<JoinHandle<()>>,
    trigger: &TriggerSender,
    wakeup: W,
) -> io::Result<()>
where
    W: FnOnce(&TriggerSender) -> io::Result<()>,
{
    match wakeup(trigger) {
        Ok(()) => join_worker(thread),
        Err(error) if error.kind() == ErrorKind::BrokenPipe => {
            let join_result = join_worker(thread);
            if join_result.is_err() {
                join_result
            } else {
                Err(error)
            }
        }
        Err(error) => {
            let _ = thread.take();
            Err(error)
        }
    }
}

fn join_worker(thread: &mut Option<JoinHandle<()>>) -> io::Result<()> {
    thread
        .take()
        .map(|thread| {
            thread
                .join()
                .map_err(|_| io::Error::new(ErrorKind::Other, "ALSA worker thread panicked"))
        })
        .unwrap_or(Ok(()))
}

fn stop_worker(thread: &mut Option<JoinHandle<()>>, trigger: &TriggerSender) -> io::Result<()> {
    stop_worker_with(thread, trigger, TriggerSender::wakeup)
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = stop_worker(&mut self.thread, &self.trigger);
    }
}

#[derive(Debug, Eq, PartialEq)]
enum PlayAction {
    Start,
    Resume,
    Noop,
}

fn play_action(
    direction: StreamType,
    can_pause: bool,
    state: alsa::pcm::State,
) -> Result<PlayAction, PlayStreamError> {
    if state == alsa::pcm::State::Disconnected {
        return Err(PlayStreamError::DeviceNotAvailable);
    }

    match (direction, state) {
        (_, alsa::pcm::State::Running) => Ok(PlayAction::Noop),
        (StreamType::Output, alsa::pcm::State::Prepared) => Ok(PlayAction::Noop),
        (StreamType::Input, alsa::pcm::State::Prepared) => Ok(PlayAction::Start),
        (_, alsa::pcm::State::Paused) if can_pause => Ok(PlayAction::Resume),
        (_, alsa::pcm::State::Paused) => Err(unsupported_play_error()),
        _ => Err(PlayStreamError::Fault(format!(
            "cannot play ALSA stream from state {state:?}"
        ))),
    }
}

fn unsupported_play_error() -> PlayStreamError {
    PlayStreamError::Unsupported("ALSA PCM does not support pause or resume".to_string())
}

fn apply_play_action(
    action: Result<PlayAction, PlayStreamError>,
    start: &mut dyn FnMut() -> Result<(), PlayStreamError>,
    resume: &mut dyn FnMut() -> Result<(), PlayStreamError>,
) -> Result<(), PlayStreamError> {
    match action? {
        PlayAction::Start => start(),
        PlayAction::Resume => resume(),
        PlayAction::Noop => Ok(()),
    }
}

fn unsupported_pause_error() -> PauseStreamError {
    PauseStreamError::Unsupported("ALSA PCM does not support pause".to_string())
}

fn pause_error(can_pause: bool, state: alsa::pcm::State) -> Option<PauseStreamError> {
    if state == alsa::pcm::State::Disconnected {
        Some(PauseStreamError::DeviceNotAvailable)
    } else if !can_pause {
        Some(unsupported_pause_error())
    } else {
        None
    }
}

impl StreamTrait for Stream {
    fn play(&self) -> Result<(), PlayStreamError> {
        let mut start = || self.inner.channel.start().map_err(PlayStreamError::from);
        let mut resume = || {
            self.inner
                .channel
                .pause(false)
                .map_err(PlayStreamError::from)
        };
        apply_play_action(
            play_action(
                self.inner.direction,
                self.inner.can_pause,
                self.inner.channel.state(),
            ),
            &mut start,
            &mut resume,
        )
    }
    fn pause(&self) -> Result<(), PauseStreamError> {
        if let Some(error) = pause_error(self.inner.can_pause, self.inner.channel.state()) {
            return Err(error);
        }
        self.inner.channel.pause(true).map_err(Into::into)
    }
}

fn set_hw_params_from_format(
    pcm_handle: &alsa::pcm::PCM,
    config: &StreamConfig,
    sample_format: SampleFormat,
) -> Result<bool, AlsaStreamError> {
    let hw_params = alsa::pcm::HwParams::any(pcm_handle)?;
    hw_params.set_access(alsa::pcm::Access::RWInterleaved)?;

    let sample_format = if cfg!(target_endian = "big") {
        match sample_format {
            SampleFormat::I8 => alsa::pcm::Format::S8,
            SampleFormat::I16 => alsa::pcm::Format::S16BE,
            // SampleFormat::I24 => alsa::pcm::Format::S24BE,
            SampleFormat::I32 => alsa::pcm::Format::S32BE,
            // SampleFormat::I48 => alsa::pcm::Format::S48BE,
            // SampleFormat::I64 => alsa::pcm::Format::S64BE,
            SampleFormat::U8 => alsa::pcm::Format::U8,
            SampleFormat::U16 => alsa::pcm::Format::U16BE,
            // SampleFormat::U24 => alsa::pcm::Format::U24BE,
            SampleFormat::U32 => alsa::pcm::Format::U32BE,
            // SampleFormat::U48 => alsa::pcm::Format::U48BE,
            // SampleFormat::U64 => alsa::pcm::Format::U64BE,
            SampleFormat::F32 => alsa::pcm::Format::FloatBE,
            SampleFormat::F64 => alsa::pcm::Format::Float64BE,
            sample_format => {
                return Err(AlsaStreamError::Unsupported(format!(
                    "Sample format '{}' is not supported by this backend",
                    sample_format
                )))
            }
        }
    } else {
        match sample_format {
            SampleFormat::I8 => alsa::pcm::Format::S8,
            SampleFormat::I16 => alsa::pcm::Format::S16LE,
            // SampleFormat::I24 => alsa::pcm::Format::S24LE,
            SampleFormat::I32 => alsa::pcm::Format::S32LE,
            // SampleFormat::I48 => alsa::pcm::Format::S48LE,
            // SampleFormat::I64 => alsa::pcm::Format::S64LE,
            SampleFormat::U8 => alsa::pcm::Format::U8,
            SampleFormat::U16 => alsa::pcm::Format::U16LE,
            // SampleFormat::U24 => alsa::pcm::Format::U24LE,
            SampleFormat::U32 => alsa::pcm::Format::U32LE,
            // SampleFormat::U48 => alsa::pcm::Format::U48LE,
            // SampleFormat::U64 => alsa::pcm::Format::U64LE,
            SampleFormat::F32 => alsa::pcm::Format::FloatLE,
            SampleFormat::F64 => alsa::pcm::Format::Float64LE,
            sample_format => {
                return Err(AlsaStreamError::Unsupported(format!(
                    "Sample format '{}' is not supported by this backend",
                    sample_format
                )))
            }
        }
    };

    hw_params.set_format(sample_format)?;
    hw_params.set_rate(config.sample_rate.0, alsa::ValueOr::Nearest)?;
    hw_params.set_channels(config.channels as u32)?;

    match config.buffer_size {
        BufferSize::Fixed(v) => {
            hw_params.set_period_size_near((v / 4) as alsa::pcm::Frames, alsa::ValueOr::Nearest)?;
            hw_params.set_buffer_size(v as alsa::pcm::Frames)?;
        }
        BufferSize::Default => {
            // These values together represent a moderate latency and wakeup interval.
            // Without them, we are at the mercy of the device
            hw_params.set_period_time_near(25_000, alsa::ValueOr::Nearest)?;
            hw_params.set_buffer_time_near(100_000, alsa::ValueOr::Nearest)?;
        }
    }

    pcm_handle.hw_params(&hw_params)?;

    Ok(hw_params.can_pause())
}

fn set_sw_params_from_format(
    pcm_handle: &alsa::pcm::PCM,
    config: &StreamConfig,
    stream_type: alsa::Direction,
) -> Result<usize, AlsaStreamError> {
    let sw_params = pcm_handle.sw_params_current()?;

    let period_len = {
        let (buffer, period) = pcm_handle.get_params()?;
        if buffer == 0 {
            return Err(AlsaStreamError::Classified {
                class: AlsaErrorClass::Fault,
                description: "initialization resulted in a null buffer".to_string(),
            });
        }
        sw_params.set_avail_min(period as alsa::pcm::Frames)?;

        let start_threshold = start_threshold(stream_type, buffer, period)?;
        sw_params.set_start_threshold(start_threshold.try_into().unwrap())?;

        period as usize * config.channels as usize
    };

    sw_params.set_tstamp_mode(true)?;
    sw_params.set_tstamp_type(alsa::pcm::TstampType::MonotonicRaw)?;

    // tstamp_type param cannot be changed after the device is opened.
    // The default tstamp_type value on most Linux systems is "monotonic",
    // let's try to use it if setting the tstamp_type fails.
    if pcm_handle.sw_params(&sw_params).is_err() {
        sw_params.set_tstamp_type(alsa::pcm::TstampType::Monotonic)?;
        pcm_handle.sw_params(&sw_params)?;
    }

    Ok(period_len)
}

fn start_threshold(
    stream_type: alsa::Direction,
    buffer: u64,
    period: u64,
) -> Result<u64, AlsaStreamError> {
    match stream_type {
        alsa::Direction::Playback => {
            buffer
                .checked_sub(period)
                .ok_or_else(|| AlsaStreamError::Classified {
                    class: AlsaErrorClass::Fault,
                    description: format!(
                        "playback buffer size {buffer} is smaller than period size {period}"
                    ),
                })
        }
        alsa::Direction::Capture => Ok(1),
    }
}

impl From<alsa::Error> for BackendSpecificError {
    fn from(err: alsa::Error) -> Self {
        BackendSpecificError {
            description: err.to_string(),
        }
    }
}

impl From<alsa::Error> for BuildStreamError {
    fn from(err: alsa::Error) -> Self {
        match err.errno() {
            libc::EBUSY => Self::DeviceBusy,
            libc::ENOENT | libc::ENODEV => Self::DeviceNotAvailable,
            libc::EINVAL => Self::InvalidArgument,
            _ => BackendSpecificError {
                description: err.to_string(),
            }
            .into(),
        }
    }
}

impl From<alsa::Error> for SupportedStreamConfigsError {
    fn from(err: alsa::Error) -> Self {
        match err.errno() {
            libc::EBUSY => Self::DeviceBusy,
            libc::ENOENT | libc::ENODEV => Self::DeviceNotAvailable,
            libc::EINVAL => Self::InvalidArgument,
            _ => BackendSpecificError {
                description: err.to_string(),
            }
            .into(),
        }
    }
}

impl From<alsa::Error> for DefaultStreamConfigError {
    fn from(err: alsa::Error) -> Self {
        match err.errno() {
            libc::EBUSY => Self::DeviceBusy,
            libc::ENOENT | libc::ENODEV => Self::DeviceNotAvailable,
            _ => BackendSpecificError {
                description: err.to_string(),
            }
            .into(),
        }
    }
}

impl From<alsa::Error> for PlayStreamError {
    fn from(err: alsa::Error) -> Self {
        match classify_alsa_errno(err.errno()) {
            AlsaErrorClass::Disconnected => Self::DeviceNotAvailable,
            AlsaErrorClass::Busy => Self::DeviceBusy,
            AlsaErrorClass::Unsupported => Self::Unsupported(err.to_string()),
            AlsaErrorClass::Fault => Self::Fault(err.to_string()),
        }
    }
}

impl From<alsa::Error> for PauseStreamError {
    fn from(err: alsa::Error) -> Self {
        match classify_alsa_errno(err.errno()) {
            AlsaErrorClass::Disconnected => Self::DeviceNotAvailable,
            AlsaErrorClass::Busy => Self::DeviceBusy,
            AlsaErrorClass::Unsupported => Self::Unsupported(err.to_string()),
            AlsaErrorClass::Fault => Self::Fault(err.to_string()),
        }
    }
}

impl From<alsa::Error> for StreamError {
    fn from(err: alsa::Error) -> Self {
        match classify_alsa_errno(err.errno()) {
            AlsaErrorClass::Disconnected => Self::DeviceNotAvailable,
            AlsaErrorClass::Busy => Self::DeviceBusy,
            AlsaErrorClass::Unsupported => Self::Unsupported(err.to_string()),
            AlsaErrorClass::Fault => Self::Fault(err.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_output_device_names_the_pcm_without_opening_it() {
        let name = "hw:CARD=UAC2Gadget,DEV=0";
        let device = exact_output_device(name).unwrap();
        assert_eq!(device.name().unwrap(), name);
        let handles = device.handles.lock().unwrap();
        assert!(handles.playback.is_none());
        assert!(handles.capture.is_none());
    }

    #[test]
    fn only_exact_output_devices_report_recovered_underruns() {
        let exact = exact_output_device("hw:CARD=UAC2Gadget,DEV=0").unwrap();
        assert!(exact.reports_output_underruns);
        assert!(!default_output_device().unwrap().reports_output_underruns);
        assert!(!default_input_device().unwrap().reports_output_underruns);
    }

    #[test]
    fn pollerr_xrun_uses_recovery_flow_without_repeating_generic_errors() {
        assert_eq!(
            classify_poll_error(alsa::poll::Flags::ERR, alsa::pcm::State::XRun, None),
            PollErrorFlow::XRun
        );
        assert_eq!(
            classify_poll_error(
                alsa::poll::Flags::ERR,
                alsa::pcm::State::Running,
                Some(libc::EPIPE)
            ),
            PollErrorFlow::XRun
        );
        assert_eq!(
            classify_poll_error(alsa::poll::Flags::OUT, alsa::pcm::State::Prepared, None),
            PollErrorFlow::Continue
        );
    }

    #[test]
    fn pollerr_suspended_and_disconnected_states_are_errors() {
        assert_eq!(
            classify_poll_error(alsa::poll::Flags::ERR, alsa::pcm::State::Suspended, None),
            PollErrorFlow::Error(AlsaErrorClass::Fault)
        );
        assert_eq!(
            classify_poll_error(alsa::poll::Flags::ERR, alsa::pcm::State::Disconnected, None),
            PollErrorFlow::Error(AlsaErrorClass::Disconnected)
        );
    }

    #[test]
    fn pollerr_preserves_disconnect_and_errno_classes() {
        assert_eq!(
            classify_poll_error(
                alsa::poll::Flags::ERR,
                alsa::pcm::State::Running,
                Some(libc::ENODEV),
            ),
            PollErrorFlow::Error(AlsaErrorClass::Disconnected)
        );
        assert_eq!(
            classify_poll_error(
                alsa::poll::Flags::ERR,
                alsa::pcm::State::Running,
                Some(libc::EBUSY),
            ),
            PollErrorFlow::Error(AlsaErrorClass::Busy)
        );
        assert_eq!(
            classify_poll_error(
                alsa::poll::Flags::ERR,
                alsa::pcm::State::Running,
                Some(libc::EINVAL),
            ),
            PollErrorFlow::Error(AlsaErrorClass::Unsupported)
        );
        assert_eq!(
            classify_poll_error(
                alsa::poll::Flags::ERR,
                alsa::pcm::State::Running,
                Some(libc::EIO),
            ),
            PollErrorFlow::Error(AlsaErrorClass::Fault)
        );
    }

    #[test]
    fn pollerr_combined_with_output_still_selects_output() {
        assert_eq!(
            stream_type_from_revents(alsa::poll::Flags::ERR | alsa::poll::Flags::OUT),
            Some(StreamType::Output)
        );
        assert_eq!(
            classify_poll_error(
                alsa::poll::Flags::ERR | alsa::poll::Flags::OUT,
                alsa::pcm::State::Running,
                None,
            ),
            PollErrorFlow::Continue
        );
    }

    #[test]
    fn xrun_recovery_prepares_playback_and_starts_capture() {
        assert_eq!(
            xrun_recovery_action(StreamType::Output),
            XrunRecoveryAction::Prepare
        );
        assert_eq!(
            xrun_recovery_action(StreamType::Input),
            XrunRecoveryAction::PrepareAndStart
        );

        let mut playback_prepare_calls = 0;
        let mut playback_start_calls = 0;
        recover_xrun_with(
            StreamType::Output,
            || {
                playback_prepare_calls += 1;
                Ok::<(), ()>(())
            },
            || {
                playback_start_calls += 1;
                Ok::<(), ()>(())
            },
        )
        .unwrap();
        assert_eq!(playback_prepare_calls, 1);
        assert_eq!(playback_start_calls, 0);

        let mut capture_prepare_calls = 0;
        let mut capture_start_calls = 0;
        recover_xrun_with(
            StreamType::Input,
            || {
                capture_prepare_calls += 1;
                Ok::<(), ()>(())
            },
            || {
                capture_start_calls += 1;
                Ok::<(), ()>(())
            },
        )
        .unwrap();
        assert_eq!(capture_prepare_calls, 1);
        assert_eq!(capture_start_calls, 1);
    }

    #[test]
    fn start_threshold_preserves_playback_and_capture_rules() {
        assert_eq!(
            start_threshold(alsa::Direction::Playback, 256, 64).unwrap(),
            192
        );
        assert_eq!(
            start_threshold(alsa::Direction::Capture, 256, 64).unwrap(),
            1
        );
    }

    #[test]
    fn write_attempt_classifies_underrun_and_terminal_errors() {
        assert_eq!(
            classify_write_attempt(128, Err(libc::EPIPE)),
            WriteAttempt::RecoverUnderrun
        );
        assert_eq!(
            classify_write_attempt(128, Err(libc::ENODEV)),
            WriteAttempt::Stop(AlsaErrorClass::Disconnected)
        );
        assert_eq!(
            classify_write_attempt(128, Err(libc::EBUSY)),
            WriteAttempt::Stop(AlsaErrorClass::Busy)
        );
        assert_eq!(
            classify_write_attempt(128, Err(libc::EINVAL)),
            WriteAttempt::Stop(AlsaErrorClass::Unsupported)
        );
    }

    #[test]
    fn write_attempt_rejects_partial_success_as_a_fault() {
        assert_eq!(
            classify_write_attempt(128, Ok(64)),
            WriteAttempt::Stop(AlsaErrorClass::Fault)
        );
        assert_eq!(classify_write_attempt(128, Ok(128)), WriteAttempt::Complete);
    }

    #[test]
    fn terminal_worker_drop_ignores_closed_trigger_pipe() {
        let (trigger, receiver) = trigger().unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            drop(receiver);
            done_tx.send(()).unwrap();
        });
        done_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("terminal worker did not exit");

        let mut worker = Some(worker);
        assert_eq!(
            stop_worker(&mut worker, &trigger).unwrap_err().kind(),
            ErrorKind::BrokenPipe
        );

        assert!(worker.is_none());
        assert_eq!(trigger.wakeup().unwrap_err().kind(), ErrorKind::BrokenPipe);
    }

    #[test]
    fn stop_worker_retries_interrupted_wakeup_before_bounded_join() {
        let (trigger, receiver) = trigger().unwrap();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            let mut descriptor = libc::pollfd {
                fd: receiver.0,
                events: libc::POLLIN,
                revents: 0,
            };
            let result = unsafe { libc::poll(&mut descriptor, 1, 250) };
            let woke = result == 1 && descriptor.revents & libc::POLLIN != 0;
            if woke {
                let _ = receiver.clear_pipe();
            }
            done_tx.send(woke).unwrap();
        });

        let mut attempts = 0;
        let mut worker = Some(worker);
        let stop_result = stop_worker_with(&mut worker, &trigger, |trigger| {
            trigger.wakeup_with(|fd, buffer, length| {
                attempts += 1;
                if attempts == 1 {
                    return Err(io::Error::from(ErrorKind::Interrupted));
                }
                let ret = unsafe { libc::write(fd, buffer as *const _, length) };
                if ret == -1 {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(ret as usize)
                }
            })
        });
        let woke = done_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("worker wakeup observation timed out");

        assert!(stop_result.is_ok());
        assert!(woke);
        assert_eq!(attempts, 2);
        assert!(worker.is_none());
    }

    #[test]
    fn wakeup_retries_repeated_interrupted_writes_without_bounded_failure() {
        let (trigger, receiver) = trigger().unwrap();
        let mut attempts = 0;
        trigger
            .wakeup_with(|_, _, length| {
                attempts += 1;
                if attempts <= 4 {
                    Err(io::Error::from(ErrorKind::Interrupted))
                } else {
                    Ok(length)
                }
            })
            .unwrap();

        assert_eq!(attempts, 5);
        drop(receiver);
    }

    #[test]
    fn wakeup_rejects_partial_writes_as_a_fault() {
        let (trigger, receiver) = trigger().unwrap();
        let error = trigger
            .wakeup_with(|_, _, length| Ok(length - 1))
            .unwrap_err();

        assert_eq!(error.kind(), ErrorKind::WriteZero);
        drop(receiver);
    }

    #[test]
    fn play_state_matrix_covers_prepared_running_and_paused_actions() {
        assert!(matches!(
            play_action(StreamType::Output, false, alsa::pcm::State::Prepared),
            Ok(PlayAction::Noop)
        ));
        assert!(matches!(
            play_action(StreamType::Input, false, alsa::pcm::State::Prepared),
            Ok(PlayAction::Start)
        ));
        assert!(matches!(
            play_action(StreamType::Output, true, alsa::pcm::State::Running),
            Ok(PlayAction::Noop)
        ));
        assert!(matches!(
            play_action(StreamType::Input, true, alsa::pcm::State::Running),
            Ok(PlayAction::Noop)
        ));
        assert!(matches!(
            play_action(StreamType::Input, true, alsa::pcm::State::Paused),
            Ok(PlayAction::Resume)
        ));
        assert!(matches!(
            play_action(StreamType::Output, true, alsa::pcm::State::Paused),
            Ok(PlayAction::Resume)
        ));
    }

    #[test]
    fn play_state_matrix_returns_typed_invalid_state_errors() {
        assert!(matches!(
            play_action(StreamType::Output, false, alsa::pcm::State::Paused),
            Err(PlayStreamError::Unsupported(message))
                if message == "ALSA PCM does not support pause or resume"
        ));
        assert!(matches!(
            play_action(StreamType::Input, false, alsa::pcm::State::Paused),
            Err(PlayStreamError::Unsupported(message))
                if message == "ALSA PCM does not support pause or resume"
        ));
        assert!(matches!(
            play_action(StreamType::Output, true, alsa::pcm::State::Disconnected),
            Err(PlayStreamError::DeviceNotAvailable)
        ));
        assert!(matches!(
            play_action(StreamType::Input, true, alsa::pcm::State::Disconnected),
            Err(PlayStreamError::DeviceNotAvailable)
        ));
        assert!(matches!(
            play_action(StreamType::Output, true, alsa::pcm::State::Open),
            Err(PlayStreamError::Fault(message)) if message.contains("Open")
        ));
        assert!(matches!(
            play_action(StreamType::Input, true, alsa::pcm::State::Open),
            Err(PlayStreamError::Fault(message)) if message.contains("Open")
        ));
    }

    #[test]
    fn prepared_playback_does_not_invoke_start_when_start_would_fail() {
        let mut start_calls = 0;
        let mut resume_calls = 0;
        let result = apply_play_action(
            play_action(StreamType::Output, false, alsa::pcm::State::Prepared),
            &mut || {
                start_calls += 1;
                Err(PlayStreamError::Fault(
                    "snd_pcm_start: Broken pipe (32)".to_string(),
                ))
            },
            &mut || {
                resume_calls += 1;
                Ok(())
            },
        );

        assert!(result.is_ok());
        assert_eq!(start_calls, 0);
        assert_eq!(resume_calls, 0);
    }

    #[test]
    fn pause_without_hardware_support_is_typed_unsupported() {
        assert!(matches!(
            pause_error(false, alsa::pcm::State::Prepared),
            Some(PauseStreamError::Unsupported(message)) if message.contains("does not support pause")
        ));
        assert!(matches!(
            pause_error(false, alsa::pcm::State::Disconnected),
            Some(PauseStreamError::DeviceNotAvailable)
        ));
    }

    #[test]
    fn pause_error_for_supported_pcm_is_deferred_to_alsa() {
        assert!(pause_error(true, alsa::pcm::State::Prepared).is_none());
    }
}
