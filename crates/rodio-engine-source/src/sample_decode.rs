use realtime_engine::synth::SampleBuffer;
use std::io::Read;
use std::path::Path;

const WAVE_FORMAT_EXTENSIBLE: [u8; 2] = 0xfffe_u16.to_le_bytes();
/// The largest decoded sample, about 2.4 minutes of 44.1 kHz stereo: decoding briefly holds
/// the file, its samples and their mono fold, so a much longer file could exhaust a 512 MB board.
pub(crate) const MAX_DECODED_SAMPLE_BYTES: u64 = 48 * 1024 * 1024;

pub fn decode_sample_file(path: impl AsRef<Path>) -> Option<SampleBuffer> {
    if std::fs::metadata(path.as_ref()).ok()?.len() > MAX_DECODED_SAMPLE_BYTES {
        return None;
    }
    let bytes = std::fs::read(path.as_ref()).ok()?;
    if let Some(buffer) = hound::WavReader::new(bytes.as_slice())
        .ok()
        .and_then(decode_wav)
    {
        return Some(buffer);
    }
    let normalized = normalize_wav_chunks(&bytes)?;
    drop(bytes);
    decode_wav(hound::WavReader::new(normalized.as_slice()).ok()?)
}

/// Whether the decoder refuses this file for its length alone, so hosts can say it is too long.
pub fn sample_too_long(path: impl AsRef<Path>) -> bool {
    let path = path.as_ref();
    std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > MAX_DECODED_SAMPLE_BYTES)
        || hound::WavReader::open(path).is_ok_and(|reader| decoded_too_large(reader.len()))
}

fn decoded_too_large(sample_count: u32) -> bool {
    u64::from(sample_count) * std::mem::size_of::<f32>() as u64 > MAX_DECODED_SAMPLE_BYTES
}

fn decode_wav<R: Read>(mut reader: hound::WavReader<R>) -> Option<SampleBuffer> {
    let spec = reader.spec();
    let channels = spec.channels;
    let sample_rate = spec.sample_rate;
    if decoded_too_large(reader.len()) {
        return None;
    }
    let samples = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .ok()?,
        hound::SampleFormat::Int => {
            if spec.bits_per_sample == 0 || spec.bits_per_sample > 32 {
                return None;
            }
            let scale = (1_u64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|sample| sample.map(|sample| sample as f32 / scale))
                .collect::<Result<Vec<_>, _>>()
                .ok()?
        }
    };
    if channels == 0
        || sample_rate == 0
        || samples.is_empty()
        || samples.len() % usize::from(channels) != 0
        || samples.iter().any(|sample| !sample.is_finite())
    {
        return None;
    }
    Some(SampleBuffer {
        samples: fold_to_mono(samples, usize::from(channels)).into(),
        channels: 1,
        sample_rate,
    })
}

/// Sample voices play the average of the first two channels, so that is all a load keeps.
fn fold_to_mono(samples: Vec<f32>, channels: usize) -> Vec<f32> {
    if channels == 1 {
        return samples;
    }
    samples
        .chunks_exact(channels)
        .map(|frame| (frame[0] + frame[1]) * 0.5)
        .collect()
}

struct RiffChunk<'a> {
    offset: usize,
    id: &'a [u8],
    data: &'a [u8],
    raw: &'a [u8],
    truncated: bool,
}

struct RiffChunkIter<'a> {
    bytes: &'a [u8],
    offset: usize,
    finished: bool,
}

impl<'a> RiffChunkIter<'a> {
    fn malformed(&mut self) -> Option<Result<RiffChunk<'a>, RiffChunkError>> {
        self.finished = true;
        Some(Err(RiffChunkError))
    }

    /// A final `data` chunk that runs past the end of the file, as left by an interrupted or
    /// streaming recorder, keeps the bytes present; any other overlong chunk is malformed.
    fn truncated_data(
        &mut self,
        offset: usize,
        id: &'a [u8],
        header_end: usize,
    ) -> Option<Result<RiffChunk<'a>, RiffChunkError>> {
        if id != b"data" {
            return self.malformed();
        }
        self.finished = true;
        Some(Ok(RiffChunk {
            offset,
            id,
            data: &self.bytes[header_end..],
            raw: &self.bytes[offset..],
            truncated: true,
        }))
    }
}

impl<'a> Iterator for RiffChunkIter<'a> {
    type Item = Result<RiffChunk<'a>, RiffChunkError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished || self.offset == self.bytes.len() {
            return None;
        }

        let offset = self.offset;
        let Some(header_end) = offset.checked_add(8) else {
            return self.malformed();
        };
        if header_end > self.bytes.len() {
            self.finished = true;
            return None;
        }
        let size = u32::from_le_bytes([
            self.bytes[header_end - 4],
            self.bytes[header_end - 3],
            self.bytes[header_end - 2],
            self.bytes[header_end - 1],
        ]) as usize;
        let id = &self.bytes[offset..header_end - 4];
        let data_end = header_end.checked_add(size);
        let next = data_end.and_then(|end| end.checked_add(size & 1));
        let (Some(data_end), Some(next)) = (data_end, next) else {
            return self.truncated_data(offset, id, header_end);
        };
        if next > self.bytes.len() {
            return self.truncated_data(offset, id, header_end);
        }

        self.offset = next;
        Some(Ok(RiffChunk {
            offset,
            id,
            data: &self.bytes[header_end..data_end],
            raw: &self.bytes[offset..next],
            truncated: false,
        }))
    }
}

struct RiffChunkError;

fn riff_chunks(bytes: &[u8]) -> RiffChunkIter<'_> {
    RiffChunkIter {
        bytes,
        offset: 12,
        finished: false,
    }
}

fn needs_data_rewrite(chunk: &RiffChunk<'_>, block_align: usize) -> bool {
    chunk.id == b"data"
        && (chunk.truncated || (block_align > 0 && !chunk.data.len().is_multiple_of(block_align)))
}

fn normalize_wav_chunks(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut fmt_offset = None;
    let mut trim_fmt = false;
    let mut block_align = None;
    for chunk in riff_chunks(bytes) {
        let chunk = chunk.ok()?;
        let size = chunk.data.len();
        if chunk.id == b"fmt " && size >= 16 {
            fmt_offset = Some(chunk.offset);
            trim_fmt = size > 16 && chunk.data[0..2] != WAVE_FORMAT_EXTENSIBLE;
            block_align = Some(u16::from_le_bytes(chunk.data[12..14].try_into().ok()?) as usize);
        }
    }
    let fmt_offset = fmt_offset?;
    let block_align = block_align?;
    let mut changed = trim_fmt;
    for chunk in riff_chunks(bytes) {
        let chunk = chunk.ok()?;
        if needs_data_rewrite(&chunk, block_align) {
            changed = true;
        }
    }
    if !changed {
        return None;
    }

    let mut normalized = Vec::with_capacity(bytes.len());
    normalized.extend_from_slice(&bytes[..12]);
    for chunk in riff_chunks(bytes) {
        let chunk = chunk.ok()?;
        let size = chunk.data.len();
        if chunk.offset == fmt_offset && trim_fmt {
            normalized.extend_from_slice(b"fmt ");
            normalized.extend_from_slice(&16_u32.to_le_bytes());
            normalized.extend_from_slice(&chunk.data[..16]);
        } else if needs_data_rewrite(&chunk, block_align) {
            let normalized_size = size - size.checked_rem(block_align).unwrap_or(0);
            normalized.extend_from_slice(b"data");
            normalized.extend_from_slice(&(normalized_size as u32).to_le_bytes());
            normalized.extend_from_slice(&chunk.data[..normalized_size]);
            if normalized_size & 1 != 0 {
                normalized.push(0);
            }
        } else {
            normalized.extend_from_slice(chunk.raw);
        }
    }
    let riff_size = (normalized.len() - 8) as u32;
    normalized[4..8].copy_from_slice(&riff_size.to_le_bytes());
    Some(normalized)
}

#[cfg(test)]
mod tests;
