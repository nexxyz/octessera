use playback_runtime::sample_sandbox::{
    canonical_sample_root, contained_sample_file, is_wav_sample, reject_symlink_components,
    sample_relative_path, sample_root_relative, sort_sample_entries,
};
use playback_runtime::SampleEntry;
use std::fs;
use std::path::{Path, PathBuf};

mod sample_roots;

pub(crate) use sample_roots::initialize_samples_root;
use sample_roots::{resolve_samples_root, resolve_user_samples_root};

pub fn sample_list(dir: String) -> Result<Vec<SampleEntry>, String> {
    sample_list_in(resolve_samples_root(), &dir)
}

/// The folder's entries; a failure toasts one plain sentence and logs the detail.
fn sample_list_in(root: Result<PathBuf, String>, dir: &str) -> Result<Vec<SampleEntry>, String> {
    root.and_then(|root| sample_list_from_root(&root, dir))
        .map_err(|error| {
            eprintln!("sample list {dir:?} failed: {error}");
            "Couldn't list the samples. Check the samples folder.".into()
        })
}

pub(crate) fn resolve_sample_file(path: &str) -> Option<String> {
    let root = resolve_samples_root().ok()?;
    let normalized = canonical_sample_relative_path(path).ok()?;
    if normalized == "userdata" || normalized.starts_with("userdata/") {
        let user_root = resolve_user_samples_root().ok()?;
        return resolve_sample_file_from_roots(&root, &user_root, path);
    }
    resolve_sample_file_in_root(&root, &normalized)
}

fn sample_list_from_root(root: &Path, dir: &str) -> Result<Vec<SampleEntry>, String> {
    let rel = canonical_sample_relative_path(dir)?;
    if rel == "userdata" || rel.starts_with("userdata/") {
        let user_root = resolve_user_samples_root()?;
        return sample_list_from_roots(root, &user_root, dir);
    }
    sample_list_from_roots(root, root, dir)
}

fn sample_list_from_roots(
    root: &Path,
    user_root: &Path,
    dir: &str,
) -> Result<Vec<SampleEntry>, String> {
    let rel = canonical_sample_relative_path(dir)?;
    if rel == "userdata" || rel.starts_with("userdata/") {
        let user_rel = canonical_sample_relative_path(rel.strip_prefix("userdata/").unwrap_or(""))?;
        let canon_target = canonical_sample_dir(user_root, &user_rel)?;
        let mut out = read_sample_entries(&canon_target, &user_rel, "userdata")?;
        sort_sample_entries(&mut out);
        return Ok(out);
    }
    let canon_target = canonical_sample_dir(root, &rel)?;
    let mut out = read_sample_entries(&canon_target, &rel, "samples")?;
    sort_sample_entries(&mut out);
    Ok(out)
}

fn canonical_sample_dir(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let canon_root = canonical_sample_root(root)?;
    reject_symlink_components(root, rel)?;
    let target = root.join(rel);
    let canon_target =
        fs::canonicalize(&target).map_err(|e| format!("directory not found: {e}"))?;
    if !canon_target.starts_with(&canon_root) {
        return Err("path outside samples root".to_string());
    }
    Ok(canon_target)
}

fn read_sample_entries(
    canon_target: &Path,
    rel: &str,
    virtual_prefix: &str,
) -> Result<Vec<SampleEntry>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(canon_target).map_err(|e| format!("read dir failed: {e}"))? {
        let entry = entry.map_err(|err| format!("read dir entry failed: {err}"))?;
        if let Some(sample_entry) = sample_entry_from_dir_entry(&entry, rel)? {
            out.push(if virtual_prefix.is_empty() {
                sample_entry
            } else {
                SampleEntry {
                    path: rel_join(virtual_prefix, &sample_entry.path),
                    ..sample_entry
                }
            });
        }
    }
    Ok(out)
}

fn sample_entry_from_dir_entry(
    entry: &fs::DirEntry,
    rel: &str,
) -> Result<Option<SampleEntry>, String> {
    if entry
        .file_type()
        .map_err(|err| format!("read entry type failed: {err}"))?
        .is_symlink()
    {
        return Err(format!(
            "sample tree contains a symlink: {}",
            entry.path().display()
        ));
    }
    let meta = entry
        .metadata()
        .map_err(|err| format!("read metadata failed: {err}"))?;
    let is_dir = meta.is_dir();
    if !is_dir && !meta.is_file() {
        return Err(format!(
            "sample tree contains a special entry: {}",
            entry.path().display()
        ));
    }
    let file_name = entry.file_name().to_string_lossy().to_string();
    if file_name.contains('\\') {
        return Err(format!(
            "sample tree contains an invalid filename: {}",
            entry.path().display()
        ));
    }
    if !is_dir && !is_wav_sample(&entry.path()) {
        return Ok(None);
    }
    Ok(Some(SampleEntry {
        name: file_name.clone(),
        path: rel_join(rel, &file_name),
        is_dir,
    }))
}

fn canonical_sample_relative_path(input: &str) -> Result<String, String> {
    let rel = sample_relative_path(input)?;
    if rel == "sd-card" || rel.starts_with("sd-card/") {
        return Err("SD card sample paths are not supported on desktop".to_string());
    }
    Ok(sample_root_relative(&rel).to_string())
}

fn rel_join(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_string()
    } else {
        format!("{base}/{name}")
    }
}

fn resolve_sample_file_from_roots(root: &Path, user_root: &Path, path: &str) -> Option<String> {
    let rel = canonical_sample_relative_path(path).ok()?;
    if rel.is_empty() {
        return None;
    }
    if let Some(user_rel) = rel.strip_prefix("userdata/") {
        let user_rel = canonical_sample_relative_path(user_rel).ok()?;
        return resolve_sample_file_in_root(user_root, &user_rel);
    }
    if rel == "userdata" {
        return None;
    }
    resolve_sample_file_in_root(root, &rel)
}

fn resolve_sample_file_in_root(root: &Path, rel: &str) -> Option<String> {
    contained_sample_file(root, rel)?
        .to_str()
        .map(|path| path.to_string())
}

#[cfg(test)]
mod tests;
