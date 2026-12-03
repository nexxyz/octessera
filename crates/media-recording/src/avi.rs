use super::avi_writer::{AviWriter, FinishStats};
use super::led_frame::bound_pending_leds;
use super::video_frame::encode_video_frame;
use super::{
    IngressState, LedColors, LedFrame, OledFrame, OledIngress, RecordingChunk, RecordingError,
    RecordingOutcome, OLED_FRAME_BYTES, SAMPLE_RATE, VIDEO_FPS,
};
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

const RECEIVE_TIMEOUT: Duration = Duration::from_millis(100);
const VIDEO_UNIT_FRAMES: usize = SAMPLE_RATE as usize / VIDEO_FPS as usize;
const TIMELINE_PENDING_CAP: usize = super::OLED_QUEUE_CAPACITY;

pub(crate) struct AviRecordingInput {
    pub(crate) file: File,
    pub(crate) partial_path: PathBuf,
    pub(crate) final_path: PathBuf,
    pub(crate) rx: Receiver<RecordingChunk>,
    pub(crate) stop: Arc<AtomicBool>,
    pub(crate) state: Arc<IngressState>,
    pub(crate) oled: OledIngress,
    pub(crate) max_frames: u64,
    pub(crate) file_limit: u64,
}

pub(crate) fn write_recording(
    input: AviRecordingInput,
) -> Result<RecordingOutcome, RecordingError> {
    let AviRecordingInput {
        file,
        partial_path,
        final_path,
        rx,
        stop,
        state,
        oled,
        max_frames,
        file_limit,
    } = input;
    let writer = AviWriter::new(file, partial_path, final_path, file_limit)?;
    let mut timeline = Timeline::new(writer, oled.clone());
    let mut next_input_frame = 0_u64;
    let mut gap_count = 0_u64;
    let mut gap_frames = 0_u64;
    let mut size_limited = false;
    let mut lag = WriterLag::default();

    loop {
        let chunk = if stop.load(Ordering::Acquire) {
            match rx.try_recv() {
                Ok(chunk) => chunk,
                Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => break,
            }
        } else {
            match rx.recv_timeout(RECEIVE_TIMEOUT) {
                Ok(chunk) => chunk,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        };
        state.queued_chunks.fetch_sub(1, Ordering::AcqRel);
        lag.observe(
            state.next_frame.load(Ordering::Relaxed),
            chunk.frame_offset(),
        );
        if chunk.frame_offset() > next_input_frame {
            let gap = chunk.frame_offset() - next_input_frame;
            eprintln!(
                "recording lost {} ms of audio at take time {:.1} s",
                gap * 1_000 / u64::from(SAMPLE_RATE),
                next_input_frame as f64 / f64::from(SAMPLE_RATE)
            );
            gap_count = gap_count.saturating_add(1);
            gap_frames = gap_frames.saturating_add(gap);
            let inserted = gap.min(max_frames.saturating_sub(next_input_frame));
            size_limited |= timeline.push_silence(inserted as usize);
            next_input_frame = next_input_frame.saturating_add(inserted);
        }
        if size_limited || next_input_frame >= max_frames {
            break;
        }
        let skip = next_input_frame.saturating_sub(chunk.frame_offset()) as usize;
        let available = chunk.frame_count().saturating_sub(skip);
        let frames = available.min((max_frames - next_input_frame) as usize);
        if frames != 0 {
            let samples = &chunk.samples()[skip * 2..(skip + frames) * 2];
            size_limited |= timeline.push_samples(samples);
            next_input_frame = next_input_frame.saturating_add(frames as u64);
        }
        if size_limited || next_input_frame >= max_frames {
            break;
        }
    }

    if !size_limited {
        let cursor = state.next_frame.load(Ordering::Acquire).min(max_frames);
        if cursor > next_input_frame {
            let gap = cursor - next_input_frame;
            gap_count = gap_count.saturating_add(1);
            gap_frames = gap_frames.saturating_add(gap);
            let _ = timeline.push_silence(gap as usize);
        }
    }

    let stats = FinishStats {
        frames: timeline.audio_frames(),
        gap_count,
        gap_frames,
        overflow_count: state.overflow_chunks.load(Ordering::Acquire),
        overflow_frames: state.overflow_frames.load(Ordering::Acquire),
        incomplete: gap_count != 0 || state.overflow_chunks.load(Ordering::Acquire) != 0,
        size_limited,
    };
    timeline.finish(stats, oled.material_loss_count())
}

/// Logs each new whole second the writer falls behind the audio callback, so
/// a starved or stalled writer shows up in the journal before audio is lost.
#[derive(Default)]
struct WriterLag {
    reported_seconds: u64,
}

impl WriterLag {
    fn observe(&mut self, cursor: u64, position: u64) {
        let seconds = cursor.saturating_sub(position) / u64::from(SAMPLE_RATE);
        if seconds > self.reported_seconds {
            self.reported_seconds = seconds;
            eprintln!(
                "recording writer {seconds} s behind at take time {:.1} s",
                position as f64 / f64::from(SAMPLE_RATE)
            );
        }
    }
}

struct Timeline {
    writer: AviWriter,
    oled: OledIngress,
    pending_frames: Vec<OledFrame>,
    pending_leds: Vec<LedFrame>,
    pending_audio: Vec<i16>,
    current_pixels: Box<[u8; OLED_FRAME_BYTES]>,
    current_leds: LedColors,
    encoded_pixels: Option<Vec<u8>>,
    material_loss: u64,
}

impl Timeline {
    fn new(writer: AviWriter, oled: OledIngress) -> Self {
        Self {
            writer,
            oled,
            pending_frames: Vec::new(),
            pending_leds: Vec::new(),
            pending_audio: Vec::with_capacity(VIDEO_UNIT_FRAMES * 2),
            current_pixels: Box::new([0; OLED_FRAME_BYTES]),
            current_leds: LedColors::DARK,
            encoded_pixels: None,
            material_loss: 0,
        }
    }

    fn audio_frames(&self) -> u64 {
        self.writer.audio_frames + (self.pending_audio.len() / 2) as u64
    }

    fn push_silence(&mut self, frames: usize) -> bool {
        let mut remaining = frames;
        while remaining != 0 {
            let take = remaining.min(VIDEO_UNIT_FRAMES);
            self.pending_audio
                .extend(std::iter::repeat_n(0_i16, take * 2));
            if self.flush_units() {
                return true;
            }
            remaining -= take;
        }
        false
    }

    fn push_samples(&mut self, samples: &[i16]) -> bool {
        self.pending_audio.extend_from_slice(samples);
        self.flush_units()
    }

    fn flush_units(&mut self) -> bool {
        while self.pending_audio.len() >= VIDEO_UNIT_FRAMES * 2 {
            let frame = match self.video_bytes(self.writer.audio_frames) {
                Ok(frame) => frame,
                Err(error) => {
                    self.writer.fail(error);
                    return true;
                }
            };
            let audio = self.pending_audio[..VIDEO_UNIT_FRAMES * 2].to_vec();
            match self.writer.write_unit(&frame, &audio) {
                Ok(true) => {}
                Ok(false) => return true,
                Err(error) => {
                    self.writer.fail(error);
                    return true;
                }
            }
            self.pending_audio.drain(..VIDEO_UNIT_FRAMES * 2);
        }
        false
    }

    fn video_bytes(&mut self, tick: u64) -> Result<Vec<u8>, String> {
        self.pending_frames.extend(self.oled.drain());
        let selected = self
            .pending_frames
            .iter()
            .filter(|frame| frame.audio_frame() <= tick)
            .max_by_key(|frame| (frame.audio_frame(), frame.revision()));
        if let Some(frame) = selected {
            if self.current_pixels.as_ref() != frame.pixels() {
                self.current_pixels.copy_from_slice(frame.pixels());
                self.encoded_pixels = None;
            }
        }
        self.pending_frames
            .retain(|frame| frame.audio_frame() > tick);
        self.bound_pending_frames();
        self.select_leds(tick);
        if let Some(encoded) = &self.encoded_pixels {
            return Ok(encoded.clone());
        }
        let encoded = encode_video_frame(&self.current_pixels, &self.current_leds)?;
        self.encoded_pixels = Some(encoded.clone());
        Ok(encoded)
    }

    /// Only lost audio makes a take incomplete; a dropped screen frame just
    /// holds the previous picture a little longer.
    fn finish(
        mut self,
        mut stats: FinishStats,
        ingress_screen_loss: u64,
    ) -> Result<RecordingOutcome, RecordingError> {
        if !self.pending_audio.is_empty() {
            let frame = self
                .video_bytes(self.writer.audio_frames)
                .map_err(|error| recording_error(self.writer.partial_path(), error))?;
            let audio = std::mem::take(&mut self.pending_audio);
            match self.writer.write_unit(&frame, &audio) {
                Ok(true) => {}
                Ok(false) => stats.size_limited = true,
                Err(error) => self.writer.fail(error),
            }
        }
        let dropped_screen_frames = ingress_screen_loss.saturating_add(self.material_loss);
        if dropped_screen_frames != 0 {
            eprintln!("recording dropped {dropped_screen_frames} screen frames");
        }
        stats.incomplete |= self.writer.write_failed.is_some();
        stats.frames = stats.frames.min(self.writer.audio_frames);
        self.writer.finish(stats)
    }

    fn select_leds(&mut self, tick: u64) {
        self.pending_leds.extend(self.oled.drain_leds());
        let selected = self
            .pending_leds
            .iter()
            .filter(|frame| frame.audio_frame() <= tick)
            .max_by_key(|frame| frame.audio_frame());
        if let Some(frame) = selected {
            let colors = *frame.colors();
            if self.current_leds != colors {
                if !(colors.asleep && self.current_leds.asleep) {
                    self.encoded_pixels = None;
                }
                self.current_leds = colors;
            }
        }
        self.pending_leds.retain(|frame| frame.audio_frame() > tick);
        bound_pending_leds(&mut self.pending_leds);
    }

    fn bound_pending_frames(&mut self) {
        self.pending_frames
            .sort_by_key(|frame| (frame.audio_frame(), frame.revision()));
        let mut compacted: Vec<OledFrame> = Vec::with_capacity(self.pending_frames.len());
        for frame in self.pending_frames.drain(..) {
            if let Some(previous) = compacted.last_mut() {
                if previous.audio_frame() == frame.audio_frame() {
                    *previous = frame;
                    continue;
                }
                if previous.pixels() == frame.pixels() {
                    continue;
                }
            }
            compacted.push(frame);
        }
        self.pending_frames = compacted;
        if self.pending_frames.len() > TIMELINE_PENDING_CAP {
            let newest = self.pending_frames.pop().expect("future OLED frame");
            let dropped = self.pending_frames.len() - (TIMELINE_PENDING_CAP - 1);
            self.pending_frames.truncate(TIMELINE_PENDING_CAP - 1);
            self.pending_frames.push(newest);
            self.material_loss = self.material_loss.saturating_add(dropped as u64);
        }
        self.pending_frames.shrink_to(TIMELINE_PENDING_CAP);
    }
}

fn recording_error(
    partial_path: &std::path::Path,
    error: impl std::fmt::Display,
) -> RecordingError {
    RecordingError {
        message: format!(
            "audio+video recording failed for {}: {error}",
            partial_path.display()
        ),
        partial_path: partial_path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests;
