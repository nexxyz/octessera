use super::{
    AudioOledRecording, RecorderService, RecordingError, RecordingOutcome, RecordingStartError,
    RecordingTap,
};
use std::path::PathBuf;

#[derive(Clone, Copy)]
enum RecordingMode {
    Audio,
    AudioOled,
}

/// The host's one take at a time: Audio takes and Audio+Video takes each save to their own
/// directory, and a manual Stop is remembered until the finished take is reported.
pub struct RecordingSession {
    audio: RecorderService,
    audio_oled: RecorderService,
    active: Option<RecordingMode>,
    stop_requested: bool,
}

impl RecordingSession {
    pub fn new(audio_directory: PathBuf, audio_oled_directory: PathBuf) -> Self {
        Self {
            audio: RecorderService::new(audio_directory),
            audio_oled: RecorderService::new(audio_oled_directory),
            active: None,
            stop_requested: false,
        }
    }

    /// Runs `worker_start` first on every writer thread, e.g. to keep it off the audio core.
    pub fn with_worker_start(self, worker_start: fn()) -> Self {
        Self {
            audio: self.audio.with_worker_start(worker_start),
            audio_oled: self.audio_oled.with_worker_start(worker_start),
            active: self.active,
            stop_requested: self.stop_requested,
        }
    }

    pub fn start_audio(&mut self, max_minutes: u16) -> Result<RecordingTap, RecordingStartError> {
        self.prepare_start()?;
        let tap = self.audio.start_audio(max_minutes)?;
        self.active = Some(RecordingMode::Audio);
        Ok(tap)
    }

    pub fn start_audio_oled(
        &mut self,
        max_minutes: u16,
    ) -> Result<AudioOledRecording, RecordingStartError> {
        self.prepare_start()?;
        let recording = self.audio_oled.start_audio_oled(max_minutes)?;
        self.active = Some(RecordingMode::AudioOled);
        Ok(recording)
    }

    /// A manual Stop: the writer finalizes in the background, so the caller never waits on the
    /// file system; `poll_completed` reports it.
    pub fn request_stop(&mut self) {
        let Some(mode) = self.active else {
            return;
        };
        self.recorder(mode).request_stop();
        self.stop_requested = true;
    }

    /// Whether a manual Stop ended the take that is still being finalized.
    pub fn stop_requested(&self) -> bool {
        self.stop_requested
    }

    pub fn stop_audio(&mut self) -> Result<Option<RecordingOutcome>, RecordingError> {
        self.stop_requested = false;
        let Some(mode) = self.active.take() else {
            return Ok(None);
        };
        self.recorder(mode).stop_audio()
    }

    pub fn poll_completed(&mut self) -> Result<Option<RecordingOutcome>, RecordingError> {
        let Some(mode) = self.active else {
            return Ok(None);
        };
        let result = self.recorder(mode).poll_completed();
        if !matches!(&result, Ok(None)) {
            self.active = None;
            self.stop_requested = false;
        }
        result
    }

    pub fn is_recording(&self) -> bool {
        match self.active {
            Some(RecordingMode::Audio) => self.audio.is_recording(),
            Some(RecordingMode::AudioOled) => self.audio_oled.is_recording(),
            None => false,
        }
    }

    fn recorder(&mut self, mode: RecordingMode) -> &mut RecorderService {
        match mode {
            RecordingMode::Audio => &mut self.audio,
            RecordingMode::AudioOled => &mut self.audio_oled,
        }
    }

    fn prepare_start(&mut self) -> Result<(), RecordingStartError> {
        if let Some(mode) = self.active {
            if self.is_recording() {
                return Err(RecordingStartError::AlreadyActive);
            }
            if self.recorder(mode).is_saving() {
                return Err(RecordingStartError::StillSaving);
            }
            self.stop_audio()
                .map_err(|error| RecordingStartError::Io(error.to_string()))?;
        }
        Ok(())
    }
}
