//! Keeps sample paths inside a host's sample root: relative paths only, no traversal, no
//! symlinks anywhere below the root, and only WAV files resolve.

use crate::SampleEntry;
use std::fs;
use std::path::{Path, PathBuf};

/// A requested sample path as `/`-separated parts without `.` parts; absolute paths, a drive
/// first part, empty parts and `..` are refused. On Windows a `:` anywhere can only mean a drive
/// or a data stream, so it is refused there; elsewhere it is an ordinary name character. One
/// trailing `/` is fine.
pub fn sample_relative_path(input: &str) -> Result<String, String> {
    let input = input.trim().replace('\\', "/");
    if input.is_empty() {
        return Ok(String::new());
    }
    if input.starts_with('/')
        || input
            .split('/')
            .next()
            .is_some_and(|part| part.ends_with(':'))
        || (cfg!(windows) && input.contains(':'))
    {
        return Err("absolute sample path is not allowed".into());
    }
    let mut parts = Vec::new();
    for part in input.strip_suffix('/').unwrap_or(&input).split('/') {
        if part.is_empty() {
            return Err("empty sample path part is not allowed".into());
        }
        if part == "." {
            continue;
        }
        if part == ".." {
            return Err("sample path traversal is not allowed".into());
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

/// A relative sample path below the sample root: the `samples` library prefix names the root.
pub fn sample_root_relative(relative: &str) -> &str {
    if relative == "samples" {
        return "";
    }
    relative.strip_prefix("samples/").unwrap_or(relative)
}

/// The canonical sample root, refused when the root itself is a symlink.
pub fn canonical_sample_root(root: &Path) -> Result<PathBuf, String> {
    if fs::symlink_metadata(root)
        .map_err(|error| format!("sample root metadata failed: {error}"))?
        .file_type()
        .is_symlink()
    {
        return Err("sample root is symlinked".into());
    }
    fs::canonicalize(root).map_err(|error| format!("sample root resolve failed: {error}"))
}

pub fn reject_symlink_components(root: &Path, relative: &str) -> Result<(), String> {
    let mut current = root.to_path_buf();
    for component in relative.split('/').filter(|part| !part.is_empty()) {
        current.push(component);
        if fs::symlink_metadata(&current)
            .map(|metadata| metadata.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(format!(
                "sample tree contains a symlink: {}",
                current.display()
            ));
        }
    }
    Ok(())
}

/// The canonical WAV file at `relative` below `root`, if it is one and stays inside the root.
pub fn contained_sample_file(root: &Path, relative: &str) -> Option<PathBuf> {
    let canonical_root = canonical_sample_root(root).ok()?;
    reject_symlink_components(root, relative).ok()?;
    let target = fs::canonicalize(root.join(relative)).ok()?;
    (target.starts_with(&canonical_root) && target.is_file() && is_wav_sample(&target))
        .then_some(target)
}

pub fn is_wav_sample(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
}

/// Folders first, then names without regard to case.
pub fn sort_sample_entries(entries: &mut [SampleEntry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

#[cfg(test)]
mod tests;
