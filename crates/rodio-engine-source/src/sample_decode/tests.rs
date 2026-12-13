use super::*;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

struct TempFixture {
    directory: PathBuf,
}

impl TempFixture {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "octessera-rodio-sample-decode-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        Self { directory }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.directory.join(name)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn wav_bytes(channels: u16, sample_rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_length = std::mem::size_of_val(samples) as u32;
    let block_align = channels * std::mem::size_of::<i16>() as u16;
    let byte_rate = sample_rate * u32::from(block_align);
    let riff_length = 4 + 8 + 16 + 8 + data_length;
    let mut bytes = Vec::with_capacity((riff_length + 8) as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&riff_length.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&byte_rate.to_le_bytes());
    bytes.extend_from_slice(&block_align.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_length.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

fn riff_with_chunks(chunks: &[(&[u8; 4], &[u8], u8)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    for (id, data, pad) in chunks {
        bytes.extend_from_slice(*id);
        bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(data);
        if data.len() & 1 != 0 {
            bytes.push(*pad);
        }
    }
    let riff_length = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&riff_length.to_le_bytes());
    bytes
}

#[test]
fn trailing_short_chunk_header_is_ignored_by_normalization() {
    let mut bytes = wav_bytes(2, 44_100, &[0, 16_384, -16_384]);
    bytes.extend_from_slice(b"JUNK");

    assert!(normalize_wav_chunks(&bytes).is_some());
}

#[test]
fn malformed_truncated_chunk_payload_fails_normalization() {
    let mut bytes = wav_bytes(2, 44_100, &[0]);
    bytes.extend_from_slice(b"JUNK");
    bytes.extend_from_slice(&2_u32.to_le_bytes());
    bytes.push(0);

    assert!(normalize_wav_chunks(&bytes).is_none());
}

#[test]
fn malformed_truncated_chunk_pad_fails_normalization() {
    let mut bytes = wav_bytes(2, 44_100, &[0]);
    bytes.extend_from_slice(b"JUNK");
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.push(0);

    assert!(normalize_wav_chunks(&bytes).is_none());
}

#[test]
fn normalization_preserves_odd_intervening_and_trailing_chunks() {
    let base = wav_bytes(2, 44_100, &[0]);
    let mut extended_fmt = base[20..36].to_vec();
    extended_fmt.extend_from_slice(&[0x34, 0x12]);
    let bytes = riff_with_chunks(&[
        (b"fmt ", &extended_fmt, 0),
        (b"JUNK", b"abc", 0xa5),
        (b"data", &[1, 2, 3, 4, 5], 0xa6),
        (b"LIST", b"z", 0xa7),
    ]);

    let normalized = normalize_wav_chunks(&bytes).expect("normalization should be needed");
    let chunks = riff_chunks(&normalized)
        .map(|chunk| chunk.ok().expect("normalized chunks should be valid"))
        .collect::<Vec<_>>();

    assert_eq!(chunks.len(), 4);
    assert_eq!(chunks[0].id, b"fmt ");
    assert_eq!(chunks[0].data, &extended_fmt[..16]);
    assert_eq!(chunks[1].id, b"JUNK");
    assert_eq!(chunks[1].data, b"abc");
    assert_eq!(chunks[1].raw.last(), Some(&0xa5));
    assert_eq!(chunks[2].id, b"data");
    assert_eq!(chunks[2].data, &[1, 2, 3, 4]);
    assert_eq!(chunks[3].id, b"LIST");
    assert_eq!(chunks[3].data, b"z");
    assert_eq!(chunks[3].raw.last(), Some(&0xa7));
}

#[test]
fn aligned_chunks_need_no_normalization() {
    let bytes = wav_bytes(1, 44_100, &[0, 1]);

    assert!(normalize_wav_chunks(&bytes).is_none());
}

#[test]
fn public_decoder_repairs_wav_with_short_trailing_suffixes() {
    let fixture = TempFixture::new();

    for suffix_len in 1..=7 {
        let mut bytes = wav_bytes(2, 44_100, &[0, 16_384, -16_384]);
        let suffix = [0xa5; 7];
        bytes.extend_from_slice(&suffix[..suffix_len]);
        let path = fixture.write(&format!("repairable-{suffix_len}.wav"), &bytes);

        let buffer = decode_sample_file(path).expect("repairable WAV should decode");

        assert_eq!(buffer.channels, 1);
        assert_eq!(buffer.sample_rate, 44_100);
        assert_eq!(buffer.samples.len(), 1);
    }
}

#[test]
fn public_decoder_keeps_the_whole_frames_of_a_truncated_wav() {
    let fixture = TempFixture::new();
    let mut bytes = wav_bytes(2, 44_100, &[0, 16_384, -16_384, 32_767]);
    bytes.truncate(bytes.len() - 3);
    let path = fixture.write("truncated.wav", &bytes);

    let buffer = decode_sample_file(path).expect("truncated WAV should decode");

    assert_eq!(buffer.channels, 1);
    assert_eq!(buffer.samples.len(), 1);
    assert_eq!(buffer.samples[0], 0.25);
}

#[test]
fn public_decoder_reads_a_streaming_wav_with_unknown_sizes() {
    let fixture = TempFixture::new();
    let mut bytes = wav_bytes(1, 44_100, &[0, 16_384, -16_384]);
    bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    bytes[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    let path = fixture.write("streaming.wav", &bytes);

    let buffer = decode_sample_file(path).expect("streaming WAV should decode");

    assert_eq!(buffer.samples.len(), 3);
    assert_eq!(buffer.samples[1], 0.5);
}

#[test]
fn a_wav_truncated_before_its_first_frame_still_fails_to_decode() {
    let fixture = TempFixture::new();
    let mut bytes = wav_bytes(2, 44_100, &[0, 16_384]);
    bytes.truncate(bytes.len() - 1);
    let path = fixture.write("no-frame.wav", &bytes);

    assert!(decode_sample_file(path).is_none());
}

fn extensible_fmt(channels: u16, sample_rate: u32) -> Vec<u8> {
    let block_align = channels * 2;
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&0xfffe_u16.to_le_bytes());
    fmt.extend_from_slice(&channels.to_le_bytes());
    fmt.extend_from_slice(&sample_rate.to_le_bytes());
    fmt.extend_from_slice(&(sample_rate * u32::from(block_align)).to_le_bytes());
    fmt.extend_from_slice(&block_align.to_le_bytes());
    fmt.extend_from_slice(&16_u16.to_le_bytes());
    fmt.extend_from_slice(&22_u16.to_le_bytes());
    fmt.extend_from_slice(&16_u16.to_le_bytes());
    fmt.extend_from_slice(&3_u32.to_le_bytes());
    fmt.extend_from_slice(&[
        0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b,
        0x71,
    ]);
    fmt
}

#[test]
fn public_decoder_repairs_extensible_wav_with_misaligned_data() {
    let fixture = TempFixture::new();
    let fmt = extensible_fmt(2, 48_000);
    let data = [0x00, 0x40, 0x00, 0xc0, 0xff, 0x7f, 0x01, 0x80, 0x55];
    let path = fixture.write(
        "extensible.wav",
        &riff_with_chunks(&[(b"fmt ", &fmt, 0), (b"data", &data, 0)]),
    );

    let buffer = decode_sample_file(path).expect("extensible WAV should decode");

    assert_eq!(buffer.channels, 1);
    assert_eq!(buffer.sample_rate, 48_000);
    assert_eq!(buffer.samples.len(), 2);
    assert_eq!(buffer.samples[0], 0.0);
}

#[test]
fn decodes_stereo_wav_folded_to_the_mono_average() {
    let fixture = TempFixture::new();
    let samples = [0, 16_384, -16_384, 32_767];
    let path = fixture.write("valid.wav", &wav_bytes(2, 22_050, &samples));

    let buffer = decode_sample_file(path).expect("valid WAV should decode");

    assert_eq!(buffer.channels, 1);
    assert_eq!(buffer.sample_rate, 22_050);
    let left_right = |l: f32, r: f32| (l / 32_768.0 + r / 32_768.0) * 0.5;
    assert_eq!(
        buffer.samples.as_ref(),
        [left_right(0.0, 16_384.0), left_right(-16_384.0, 32_767.0)]
    );
}

#[test]
fn a_mono_wav_keeps_its_samples() {
    let fixture = TempFixture::new();
    let path = fixture.write("mono.wav", &wav_bytes(1, 22_050, &[0, 16_384, -16_384]));

    let buffer = decode_sample_file(path).expect("mono WAV should decode");

    assert_eq!(buffer.channels, 1);
    assert_eq!(buffer.samples.as_ref(), [0.0, 0.5, -0.5]);
}

#[test]
fn missing_sample_file_fails_to_decode() {
    let fixture = TempFixture::new();

    assert!(decode_sample_file(fixture.path("missing.wav")).is_none());
}

#[test]
fn malformed_sample_file_fails_to_decode() {
    let fixture = TempFixture::new();
    let path = fixture.write("malformed.wav", b"not a WAV file");

    assert!(decode_sample_file(path).is_none());
}

#[test]
fn empty_sample_file_fails_to_decode() {
    let fixture = TempFixture::new();
    let path = fixture.write("empty.wav", &wav_bytes(1, 44_100, &[]));

    assert!(decode_sample_file(path).is_none());
}

#[test]
fn every_library_wav_decodes() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples")
        .canonicalize()
        .expect("repository sample root");
    let mut directories = vec![root];
    let mut decoded = 0;
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory).expect("sample directory") {
            let path = entry.expect("sample entry").path();
            if path.is_dir() {
                directories.push(path);
            } else if path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
            {
                let buffer = decode_sample_file(&path)
                    .unwrap_or_else(|| panic!("library WAV does not decode: {}", path.display()));
                assert_eq!(buffer.channels, 1);
                assert!(buffer.sample_rate > 0);
                assert!(!buffer.samples.is_empty());
                assert!(buffer.samples.iter().all(|sample| sample.is_finite()));
                decoded += 1;
            }
        }
    }
    assert!(decoded > 0);
}
