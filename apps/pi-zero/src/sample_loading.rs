use playback_runtime::sample_sandbox::{
    contained_sample_file, sample_relative_path, sample_root_relative,
};
use playback_runtime::SampleLoadError;
use realtime_engine::synth::SampleBuffer;
use rodio_engine_source::SampleDecodeCache;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod sample_loading_tests;

/// The sample at a library path under the board's sample root, decoded through the cache.
pub(crate) fn load_sample(
    cache: &SampleDecodeCache,
    samples_dir: &Path,
    path: &str,
) -> Result<SampleBuffer, SampleLoadError> {
    let resolved = resolve_sample_path(samples_dir, path)
        .ok_or_else(|| SampleLoadError::Unresolved(path.into()))?;
    match cache.load(&resolved) {
        Ok(Some(buffer)) => Ok(buffer),
        Ok(None) if rodio_engine_source::sample_too_long(&resolved) => {
            Err(SampleLoadError::TooLong(path.into()))
        }
        Ok(None) | Err(_) => Err(SampleLoadError::Undecodable(path.into())),
    }
}

pub(crate) fn resolve_sample_path(samples_dir: &Path, path: &str) -> Option<PathBuf> {
    let relative = sample_relative_path(path).ok()?;
    contained_sample_file(samples_dir, sample_root_relative(&relative))
}
