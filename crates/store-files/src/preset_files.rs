//! A preset is stored as `<dir>/patches/<name>.json`. Where the file system ignores letter case
//! (the desktop's NTFS), names that differ only in case reach one file: these operations act on
//! that stored file, so a save or rename under the new name takes it over instead of a second
//! preset appearing. On the boards' case-sensitive file system every name is its own preset.

use crate::{rename_atomically, write_json_atomically};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// A name that is safe as a preset file name on both hosts' file systems.
pub fn is_valid_preset_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name == name.trim()
        && !name.ends_with('.')
        && !name.chars().any(|ch| {
            ch.is_control() || matches!(ch, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
        })
        && Path::new(name)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
        && !is_windows_reserved_name(name)
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn preset_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if !is_valid_preset_name(name) {
        return Err(format!("Unsafe preset name: {name:?}"));
    }
    Ok(dir.join("patches").join(format!("{name}.json")))
}

/// The stored preset names in byte order; other files in `patches/` are skipped.
pub fn list_presets(dir: &Path) -> Result<Vec<String>, String> {
    let mut names = BTreeSet::new();
    let patch_dir = dir.join("patches");
    if patch_dir.is_dir() {
        for entry in fs::read_dir(&patch_dir).map_err(|error| error.to_string())? {
            let path = entry.map_err(|error| error.to_string())?.path();
            if !path.is_file() {
                continue;
            }
            if let Some(name) = path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".json"))
                .filter(|name| is_valid_preset_name(name))
            {
                names.insert(name.to_string());
            }
        }
    }
    Ok(names.into_iter().collect())
}

/// True when `name` reaches a stored preset.
pub fn preset_exists(dir: &Path, name: &str) -> Result<bool, String> {
    Ok(preset_path(dir, name)?.is_file())
}

/// True when `name` reaches a stored preset other than `from`.
pub fn rename_target_taken(dir: &Path, from: &str, name: &str) -> Result<bool, String> {
    let source = preset_path(dir, from)?;
    let target = preset_path(dir, name)?;
    Ok(stored_file(&target)?.is_some_and(|stored| stored != source))
}

/// Writes the preset atomically; `true` when it took over a preset whose name differs only in
/// case, which then carries the new name.
pub fn save_preset(dir: &Path, name: &str, payload: &serde_json::Value) -> Result<bool, String> {
    let path = preset_path(dir, name)?;
    let case_variant = stored_file(&path)?.filter(|stored| *stored != path);
    if let Some(case_variant) = &case_variant {
        fs::rename(case_variant, &path).map_err(|error| error.to_string())?;
    }
    write_json_atomically(&path, payload)?;
    Ok(case_variant.is_some())
}

/// Moves the stored preset `from` to `name`, so it keeps its content; `true` when it took over
/// another preset whose name differs only in case.
pub fn rename_preset(dir: &Path, from: &str, name: &str) -> Result<bool, String> {
    let failed = |error: String| format!("Rename {from} failed: {error}");
    let source = preset_path(dir, from).map_err(failed)?;
    if stored_file(&source).map_err(failed)? != Some(source.clone()) {
        return Err(failed("preset does not exist".into()));
    }
    let target = preset_path(dir, name).map_err(failed)?;
    let case_variant = stored_file(&target)
        .map_err(failed)?
        .filter(|stored| *stored != target && *stored != source);
    if let Some(case_variant) = &case_variant {
        fs::rename(case_variant, &target).map_err(|error| failed(error.to_string()))?;
    }
    rename_atomically(&source, &target).map_err(|error| failed(error.to_string()))?;
    Ok(case_variant.is_some())
}

/// Removes the preset; `false` when none is stored under `name`. A name whose file a case-only
/// rename took over is already gone, so it reports removed without touching the renamed preset.
pub fn delete_preset(dir: &Path, name: &str) -> Result<bool, String> {
    let path = preset_path(dir, name)?;
    match stored_file(&path)? {
        Some(stored) if stored == path => {
            fs::remove_file(&path).map_err(|error| error.to_string())?;
            Ok(true)
        }
        Some(_) => Ok(true),
        None => Ok(false),
    }
}

/// The stored file `path` reaches: its own entry or, where the file system ignores case, the
/// entry named like it in another case.
fn stored_file(path: &Path) -> Result<Option<PathBuf>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Ok(Some(path.to_path_buf()));
    };
    let mut case_variant = None;
    for entry in fs::read_dir(dir).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let file_name = entry.file_name();
        let Some(entry_name) = file_name.to_str() else {
            continue;
        };
        if entry_name == name {
            return Ok(Some(path.to_path_buf()));
        }
        if case_variant.is_none() && entry_name.to_lowercase() == name.to_lowercase() {
            case_variant = Some(entry.path());
        }
    }
    Ok(Some(case_variant.unwrap_or_else(|| path.to_path_buf())))
}

#[cfg(test)]
#[path = "preset_files_tests.rs"]
mod tests;
