use super::super::super::*;
use crate::validated_runtime_dir::{RuntimeFileErrorKind, RuntimeOwner, ValidatedRuntimeDir};
#[cfg(test)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const ALLOWED_NAMES: [&str; 4] = [LOCK_NAME, STATUS_NAME, STOP_NAME, FATAL_NAME];

pub(in crate::boot_oled_handoff::unix_impl) struct HandoffDirectory {
    pub(in crate::boot_oled_handoff::unix_impl) dir: ValidatedRuntimeDir,
    pub(in crate::boot_oled_handoff::unix_impl) boot_id: String,
}

impl HandoffDirectory {
    #[cfg(test)]
    pub(in crate::boot_oled_handoff::unix_impl) fn open_runtime_at(
        path: &Path,
    ) -> Result<Self, String> {
        if !path.exists() {
            std::fs::create_dir(path)
                .map_err(|error| format!("cannot create {}: {error}", path.display()))?;
            let mut permissions = std::fs::metadata(path)
                .map_err(|error| error.to_string())?
                .permissions();
            permissions.set_mode(DIRECTORY_MODE);
            std::fs::set_permissions(path, permissions).map_err(|error| error.to_string())?;
        }
        Self::open_existing_at(path)
    }

    pub(in crate::boot_oled_handoff::unix_impl) fn open_existing_at(
        path: &Path,
    ) -> Result<Self, String> {
        let dir = ValidatedRuntimeDir::open(path, RuntimeOwner::current(), DIRECTORY_MODE)?;
        Ok(Self {
            dir,
            boot_id: current_boot_id()?,
        })
    }

    pub(in crate::boot_oled_handoff::unix_impl) fn validate_entries(&self) -> Result<(), String> {
        for name in self.dir.entry_names()? {
            let mode = if name == FATAL_NAME {
                FATAL_MODE
            } else if ALLOWED_NAMES.contains(&name.as_str()) {
                continue;
            } else if let Some(mode) = atomic_temp_mode(&name) {
                mode
            } else {
                return Err(format!("unknown OLED handoff entry {name:?}"));
            };
            match self.dir.open_file(&name, mode, false) {
                Err(error) if error.kind != RuntimeFileErrorKind::Missing => {
                    return Err(error.into())
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn atomic_temp_mode(name: &str) -> Option<u32> {
    for (prefix, mode) in [
        (".status.json.tmp-", STATUS_MODE),
        (".stop.request.tmp-", STOP_MODE),
        (".fatal.json.tmp-", FATAL_MODE),
    ] {
        if let Some(request_id) = name.strip_prefix(prefix) {
            return super::valid_request_id(request_id).then_some(mode);
        }
    }
    None
}

#[cfg(board_not_orange)]
pub(in crate::boot_oled_handoff::unix_impl) fn cleanup_temporary_files(
    directory: &HandoffDirectory,
) -> Result<(), String> {
    for name in directory.dir.entry_names()? {
        if atomic_temp_mode(&name).is_some() {
            directory.dir.remove(&name)?;
        }
    }
    Ok(())
}

pub(in crate::boot_oled_handoff::unix_impl) fn current_boot_id() -> Result<String, String> {
    let boot_id = std::fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map_err(|error| format!("cannot read kernel boot_id: {error}"))?
        .trim()
        .to_string();
    if !super::valid_boot_id(&boot_id) {
        return Err("kernel boot_id is malformed".into());
    }
    Ok(boot_id)
}
