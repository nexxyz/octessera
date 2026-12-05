use super::{IngressState, RecordingChunk, RecordingError, RecordingOutcome, RecordingStatus};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

const RECEIVE_TIMEOUT: Duration = Duration::from_millis(100);

/// Where a take's audio goes, a WAV file or the AVI timeline.
pub(crate) trait TakeAudioSink {
    /// Returns whether the take reached its file-size cap.
    fn write_silence(&mut self, frames: u64) -> Result<bool, RecordingError>;
    /// Returns whether the take reached its file-size cap.
    fn write_samples(&mut self, samples: &[i16]) -> Result<bool, RecordingError>;
    /// Sees each chunk as it arrives, before any gap before it is filled.
    fn chunk_received(&mut self, _callback_cursor: u64, _chunk_offset: u64, _take_frame: u64) {}
}

pub(crate) struct FinishStats {
    pub(crate) frames: u64,
    pub(crate) gap_count: u64,
    pub(crate) gap_frames: u64,
    pub(crate) overflow_count: u64,
    pub(crate) overflow_frames: u64,
    pub(crate) incomplete: bool,
    pub(crate) size_limited: bool,
}

/// Writes the queued audio in take order until Stop, Max Time or the size cap, filling each gap
/// in the callback's frame timeline with silence; afterwards the tap no longer accepts audio.
pub(crate) fn write_take_audio(
    sink: &mut impl TakeAudioSink,
    rx: &Receiver<RecordingChunk>,
    stop: &AtomicBool,
    state: &IngressState,
    max_frames: u64,
) -> Result<FinishStats, RecordingError> {
    let mut next_frame = 0_u64;
    let mut gap_count = 0_u64;
    let mut gap_frames = 0_u64;
    let mut size_limited = false;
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
        sink.chunk_received(
            state.next_frame.load(Ordering::Relaxed),
            chunk.frame_offset(),
            next_frame,
        );
        if chunk.frame_offset() > next_frame {
            let gap = chunk.frame_offset() - next_frame;
            gap_count = gap_count.saturating_add(1);
            gap_frames = gap_frames.saturating_add(gap);
            let inserted = gap.min(max_frames.saturating_sub(next_frame));
            size_limited |= sink.write_silence(inserted)?;
            next_frame = next_frame.saturating_add(inserted);
        }
        if !size_limited && next_frame < max_frames {
            let skip = next_frame.saturating_sub(chunk.frame_offset()) as usize;
            let available = chunk.frame_count().saturating_sub(skip);
            let frames = available.min((max_frames - next_frame) as usize);
            if frames > 0 {
                let samples = &chunk.samples()[skip * 2..(skip + frames) * 2];
                size_limited |= sink.write_samples(samples)?;
                next_frame = next_frame.saturating_add(frames as u64);
            }
        }
        if size_limited || next_frame >= max_frames {
            break;
        }
    }
    let cursor = state.next_frame.load(Ordering::Acquire).min(max_frames);
    if !size_limited && cursor > next_frame {
        let gap = cursor - next_frame;
        gap_count = gap_count.saturating_add(1);
        gap_frames = gap_frames.saturating_add(gap);
        let _ = sink.write_silence(gap)?;
        next_frame = cursor;
    }
    state.accepting.store(false, Ordering::Release);
    let overflow_count = state.overflow_chunks.load(Ordering::Acquire);
    Ok(FinishStats {
        frames: next_frame,
        gap_count,
        gap_frames,
        overflow_count,
        overflow_frames: state.overflow_frames.load(Ordering::Acquire),
        incomplete: gap_count != 0 || overflow_count != 0,
        size_limited,
    })
}

/// Renames the synced partial file to its final name, `.incomplete.<ext>` when audio was lost.
pub(crate) fn publish_take(
    partial_path: &Path,
    final_path: &Path,
    stats: FinishStats,
) -> Result<RecordingOutcome, String> {
    let final_path = match (stats.incomplete, final_path.extension()) {
        (true, Some(extension)) => {
            final_path.with_extension(format!("incomplete.{}", extension.to_string_lossy()))
        }
        _ => final_path.to_path_buf(),
    };
    if final_path.exists() {
        return Err(format!(
            "final recording path already exists: {}",
            final_path.display()
        ));
    }
    fs::rename(partial_path, &final_path).map_err(|error| error.to_string())?;
    let status = if !stats.incomplete {
        RecordingStatus::Complete
    } else {
        eprintln!(
            "recording incomplete: gaps={} gap_frames={} overflows={} overflow_frames={}",
            stats.gap_count, stats.gap_frames, stats.overflow_count, stats.overflow_frames
        );
        RecordingStatus::Incomplete {
            gap_count: stats.gap_count,
            gap_frames: stats.gap_frames,
            overflow_count: stats.overflow_count,
            overflow_frames: stats.overflow_frames,
        }
    };
    Ok(RecordingOutcome {
        path: final_path,
        frames_written: stats.frames,
        status,
        size_limited: stats.size_limited,
    })
}
