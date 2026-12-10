use crate::user_data_restore::Filesystems;
use std::fs;
use std::path::Path;

pub(super) const TRANSFER_TEMP_PREFIX: &str = ".user-data-";
const SPACE_MARGIN: u64 = 4 * 1024 * 1024;

/// Checked before the upload is written: the upload and the copy staged from it both sit on the
/// store's filesystem until staging ends.
pub(super) fn validate_upload_space(available: Option<u64>, length: u64) -> Result<(), String> {
    let required = length.saturating_mul(2).saturating_add(SPACE_MARGIN);
    match available {
        Some(available) if available < required => Err("insufficient space for upload".into()),
        _ => Ok(()),
    }
}

pub(super) fn validate_free_space(
    filesystems: &dyn Filesystems,
    store_dir: &Path,
    samples_dir: &Path,
    recordings_dir: &Path,
    screen_recordings_dir: &Path,
    incoming: u64,
    media_included: bool,
) -> Result<(), String> {
    let existing = [
        store_dir,
        samples_dir,
        recordings_dir,
        screen_recordings_dir,
    ]
    .into_iter()
    .map(|dir| directory_size(filesystems, dir, dir))
    .fold(0, u64::saturating_add);
    let required = restore_space_needed(existing, incoming, media_included);
    let Some(available) = available_space(store_dir) else {
        return Ok(());
    };
    if available < required {
        return Err("insufficient space for restore".into());
    }
    Ok(())
}

/// The pre-restore backup always holds all user data. A settings-only restore then copies
/// the existing media into the new trees, so that copy and the backup coexist; a restore carrying
/// media replaces the existing media instead.
fn restore_space_needed(existing: u64, incoming: u64, media_included: bool) -> u64 {
    let copies = if media_included { 1 } else { 2 };
    existing
        .saturating_mul(copies)
        .saturating_add(incoming)
        .saturating_add(SPACE_MARGIN)
}

pub(super) fn remove_leftover_transfer_files(store_dir: &Path) {
    let Ok(entries) = fs::read_dir(store_dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some(rest) = name.strip_prefix(TRANSFER_TEMP_PREFIX) else {
            continue;
        };
        let path = entry.path();
        if rest.starts_with("upload-") {
            let _ = fs::remove_file(&path);
        } else if rest.starts_with("stage-") {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

fn directory_size(filesystems: &dyn Filesystems, root: &Path, path: &Path) -> u64 {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    if metadata.is_file() {
        return metadata.len();
    }
    if !metadata.is_dir() {
        return 0;
    }
    fs::read_dir(path)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .filter(|entry| {
            !entry
                .file_name()
                .to_string_lossy()
                .starts_with(TRANSFER_TEMP_PREFIX)
        })
        .map(|entry| entry.path())
        .filter(|entry| matches!(filesystems.is_other_filesystem(root, entry), Ok(false)))
        .map(|entry| directory_size(filesystems, root, &entry))
        .sum()
}

#[cfg(unix)]
pub(super) fn available_space(path: &Path) -> Option<u64> {
    use std::ffi::CString;
    let path = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is a NUL-terminated CString and `stats` points to writable statvfs storage.
    let result = unsafe { libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) };
    if result != 0 {
        return None;
    }
    // SAFETY: statvfs returned 0, so it initialized every field of `stats`.
    let stats = unsafe { stats.assume_init() };
    Some(stats.f_bavail.saturating_mul(stats.f_frsize))
}

#[cfg(not(unix))]
pub(super) fn available_space(_path: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::path::PathBuf;

    struct MountedAt(PathBuf);

    impl Filesystems for MountedAt {
        fn device(&self, path: &Path) -> io::Result<u64> {
            fs::symlink_metadata(path)?;
            Ok(u64::from(path.starts_with(&self.0)))
        }

        fn is_writable_dir(&self, _: &Path) -> io::Result<bool> {
            Ok(true)
        }
    }

    #[test]
    fn an_upload_needs_room_for_itself_and_its_staged_copy() {
        let length = 100 * 1024 * 1024;
        let required = 2 * length + SPACE_MARGIN;
        assert!(validate_upload_space(Some(required - 1), length).is_err());
        assert!(validate_upload_space(Some(required), length).is_ok());
        assert!(validate_upload_space(None, length).is_ok());
    }

    #[test]
    fn a_settings_only_restore_needs_the_existing_media_twice() {
        assert_eq!(restore_space_needed(100, 10, true), 110 + SPACE_MARGIN);
        assert_eq!(restore_space_needed(100, 10, false), 210 + SPACE_MARGIN);
        assert_eq!(restore_space_needed(u64::MAX, 10, false), u64::MAX);
    }

    #[test]
    fn directory_size_skips_the_sd_card_mounted_inside_samples() {
        let samples =
            std::env::temp_dir().join(format!("octessera-restore-space-{}", std::process::id()));
        let card = samples.join("SD");
        fs::create_dir_all(card.join("Kits")).unwrap();
        fs::write(samples.join("live.wav"), [0; 5]).unwrap();
        fs::write(card.join("card.wav"), [0; 100]).unwrap();
        fs::write(card.join("Kits").join("kick.wav"), [0; 1000]).unwrap();

        let size = directory_size(&MountedAt(card), &samples, &samples);

        assert_eq!(size, 5);
        let _ = fs::remove_dir_all(samples);
    }

    #[test]
    fn directory_size_leaves_out_the_upload_and_its_stage() {
        let store = std::env::temp_dir().join(format!(
            "octessera-restore-space-store-{}",
            std::process::id()
        ));
        let stage = store.join(format!("{TRANSFER_TEMP_PREFIX}stage-session"));
        fs::create_dir_all(&stage).unwrap();
        fs::write(store.join("system.json"), [0; 7]).unwrap();
        fs::write(
            store.join(format!("{TRANSFER_TEMP_PREFIX}upload-session")),
            [0; 100],
        )
        .unwrap();
        fs::write(stage.join("bundle.json"), [0; 1000]).unwrap();

        let size = directory_size(&MountedAt(store.join("none")), &store, &store);

        assert_eq!(size, 7);
        let _ = fs::remove_dir_all(store);
    }

    #[test]
    fn leftover_uploads_and_stages_are_removed_and_nothing_else() {
        let store = crate::test_temp_dir::unique_temp_path("octessera-transfer-leftovers");
        let stage = store.join(".user-data-stage-AAAA");
        fs::create_dir_all(stage.join("samples")).unwrap();
        fs::write(stage.join("samples").join("kick.wav"), [0; 3]).unwrap();
        fs::write(store.join(".user-data-upload-AAAA"), [0; 3]).unwrap();
        fs::write(store.join(".user-data-notes"), [0; 3]).unwrap();
        fs::write(store.join("system.json"), [0; 3]).unwrap();
        fs::create_dir_all(store.join("patches")).unwrap();

        remove_leftover_transfer_files(&store);

        let mut left = fs::read_dir(&store)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect::<Vec<_>>();
        left.sort();
        assert_eq!(left, [".user-data-notes", "patches", "system.json"]);
        let _ = fs::remove_dir_all(store);
    }
}
