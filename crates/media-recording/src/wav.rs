use super::take_writing::{publish_take, write_take_audio, FinishStats, TakeAudioSink};
use super::{
    IngressState, RecordingChunk, RecordingError, RecordingOutcome, RecordingStatus,
    BITS_PER_SAMPLE, CHANNELS, SAMPLE_RATE,
};
use std::fs::{self, File, OpenOptions};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

const WRITE_BUFFER_BYTES: usize = 4_096;
pub(crate) const PARTIAL_WAV_SUFFIX: &str = ".partial.wav";
const HEADER_BYTES: u64 = 44;
const FRAME_BYTES: u64 = CHANNELS as u64 * BITS_PER_SAMPLE as u64 / 8;

pub(crate) fn write_recording(
    file: File,
    partial_path: PathBuf,
    final_path: PathBuf,
    rx: Receiver<RecordingChunk>,
    stop: Arc<AtomicBool>,
    state: Arc<IngressState>,
    max_frames: u64,
) -> Result<RecordingOutcome, RecordingError> {
    let writer = WavWriter::new(file, partial_path, final_path)?;
    let (writer, stats) = write_take(writer, &rx, &stop, &state, max_frames)?;
    writer.finish(stats)
}

/// Writes the take's audio. A take that fails before a whole audio frame reached the file
/// leaves no file; one that fails later keeps its partial file for repair.
pub(crate) fn write_take<W: Write + Seek>(
    mut writer: WavWriter<W>,
    rx: &Receiver<RecordingChunk>,
    stop: &AtomicBool,
    state: &IngressState,
    max_frames: u64,
) -> Result<(WavWriter<W>, FinishStats), RecordingError> {
    match write_take_audio(&mut writer, rx, stop, state, max_frames) {
        Ok(stats) => Ok((writer, stats)),
        Err(error) => {
            writer.discard_if_silent();
            Err(error)
        }
    }
}

pub(crate) struct WavWriter<W> {
    file: W,
    partial_path: PathBuf,
    final_path: PathBuf,
}

impl<W: Write + Seek> WavWriter<W> {
    pub(crate) fn new(
        mut file: W,
        partial_path: PathBuf,
        final_path: PathBuf,
    ) -> Result<Self, RecordingError> {
        if let Err(error) = write_header(&mut file, 0) {
            // Nothing was recorded yet (a full card, typically), so no take is left behind.
            drop(file);
            let _ = fs::remove_file(&partial_path);
            return Err(recording_error(&partial_path, error));
        }
        Ok(Self {
            file,
            partial_path,
            final_path,
        })
    }

    fn write_samples(&mut self, samples: &[i16]) -> Result<(), RecordingError> {
        let mut bytes = [0_u8; WRITE_BUFFER_BYTES];
        for portion in samples.chunks(WRITE_BUFFER_BYTES / 2) {
            for (index, sample) in portion.iter().enumerate() {
                let offset = index * 2;
                bytes[offset..offset + 2].copy_from_slice(&sample.to_le_bytes());
            }
            self.file
                .write_all(&bytes[..portion.len() * 2])
                .map_err(|error| recording_error(&self.partial_path, error))?;
        }
        Ok(())
    }

    fn write_silence(&mut self, mut frames: u64) -> Result<(), RecordingError> {
        let zeros = [0_u8; WRITE_BUFFER_BYTES];
        while frames > 0 {
            let bytes = (frames * 4).min(WRITE_BUFFER_BYTES as u64) as usize;
            self.file
                .write_all(&zeros[..bytes])
                .map_err(|error| recording_error(&self.partial_path, error))?;
            frames -= (bytes / 4) as u64;
        }
        Ok(())
    }

    fn discard_if_silent(mut self) {
        let silent = self
            .file
            .stream_position()
            .is_ok_and(|end| end < HEADER_BYTES + FRAME_BYTES);
        drop(self.file);
        if silent {
            let _ = fs::remove_file(&self.partial_path);
        }
    }
}

impl<W: Write + Seek> TakeAudioSink for WavWriter<W> {
    fn write_silence(&mut self, frames: u64) -> Result<bool, RecordingError> {
        self.write_silence(frames).map(|()| false)
    }

    fn write_samples(&mut self, samples: &[i16]) -> Result<bool, RecordingError> {
        self.write_samples(samples).map(|()| false)
    }
}

impl WavWriter<File> {
    fn finish(mut self, stats: FinishStats) -> Result<RecordingOutcome, RecordingError> {
        write_header(&mut self.file, stats.frames)
            .map_err(|error| recording_error(&self.partial_path, error))?;
        self.file
            .flush()
            .map_err(|error| recording_error(&self.partial_path, error))?;
        self.file
            .sync_all()
            .map_err(|error| recording_error(&self.partial_path, error))?;
        publish_take(&self.partial_path, &self.final_path, stats)
            .map_err(|error| recording_error(&self.partial_path, error))
    }
}

fn recording_error(partial_path: &Path, error: impl std::fmt::Display) -> RecordingError {
    RecordingError {
        message: format!(
            "audio recording failed for {}: {error}",
            partial_path.display()
        ),
        partial_path: partial_path.to_path_buf(),
    }
}

/// Saves an audio take a power cut left with an empty header as `.incomplete.wav`: the sizes
/// come from the file length, and a torn trailing frame is dropped. A file this recorder did
/// not write is left untouched.
pub(crate) fn repair_partial_wav(partial_path: &Path) -> Result<RecordingOutcome, String> {
    let failed = |error: std::io::Error| format!("{}: {error}", partial_path.display());
    let name = partial_path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(PARTIAL_WAV_SUFFIX))
        .ok_or_else(|| format!("{} is not a partial WAV take", partial_path.display()))?;
    let final_path = partial_path.with_file_name(format!("{name}.incomplete.wav"));
    if final_path.exists() {
        return Err(format!("{} already exists", final_path.display()));
    }
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(partial_path)
        .map_err(failed)?;
    let mut header = [0_u8; HEADER_BYTES as usize];
    let mut expected = Cursor::new(Vec::new());
    write_header(&mut expected, 0).map_err(failed)?;
    let ours = file.read_exact(&mut header).is_ok()
        && header[..4] == expected.get_ref()[..4]
        && header[8..40] == expected.get_ref()[8..40];
    if !ours {
        return Err(format!(
            "{} is not a WAV take this recorder wrote",
            partial_path.display()
        ));
    }
    let length = file.metadata().map_err(failed)?.len();
    let frames = (length - HEADER_BYTES) / FRAME_BYTES;
    file.set_len(HEADER_BYTES + frames * FRAME_BYTES)
        .map_err(failed)?;
    write_header(&mut file, frames).map_err(failed)?;
    file.sync_all().map_err(failed)?;
    fs::rename(partial_path, &final_path).map_err(failed)?;
    Ok(RecordingOutcome {
        path: final_path,
        frames_written: frames,
        status: RecordingStatus::Incomplete {
            gap_count: 0,
            gap_frames: 0,
            overflow_count: 0,
            overflow_frames: 0,
        },
        size_limited: false,
    })
}

fn write_header(file: &mut (impl Write + Seek), frames: u64) -> std::io::Result<()> {
    let data_bytes = frames
        .checked_mul(u64::from(CHANNELS) * u64::from(BITS_PER_SAMPLE / 8))
        .ok_or_else(|| std::io::Error::other("WAV data size overflow"))?;
    let riff_size = 36_u64
        .checked_add(data_bytes)
        .filter(|size| *size <= u64::from(u32::MAX))
        .ok_or_else(|| std::io::Error::other("WAV exceeds RIFF size limit"))?;
    let data_bytes = u32::try_from(data_bytes).expect("checked RIFF data size");
    let riff_size = u32::try_from(riff_size).expect("checked RIFF size");
    file.seek(SeekFrom::Start(0))?;
    file.write_all(b"RIFF")?;
    file.write_all(&riff_size.to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16_u32.to_le_bytes())?;
    file.write_all(&1_u16.to_le_bytes())?;
    file.write_all(&CHANNELS.to_le_bytes())?;
    file.write_all(&SAMPLE_RATE.to_le_bytes())?;
    let byte_rate = SAMPLE_RATE * u32::from(CHANNELS) * u32::from(BITS_PER_SAMPLE) / 8;
    file.write_all(&byte_rate.to_le_bytes())?;
    let block_align = CHANNELS * BITS_PER_SAMPLE / 8;
    file.write_all(&block_align.to_le_bytes())?;
    file.write_all(&BITS_PER_SAMPLE.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_bytes.to_le_bytes())
}
