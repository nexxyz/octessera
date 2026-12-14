use crate::user_data_archive::{self, StagedRestore};
use serde_json::Value;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

mod filesystem;
mod recovery;
mod store_tree;
mod transaction;
use filesystem::remove_tree_within;
pub(crate) use filesystem::{Filesystems, LiveFilesystems};
pub(crate) use recovery::finish_interrupted_restore_at_boot;
use store_tree::{build_store_tree, keep_unarchived_patches};
#[cfg(test)]
pub(super) use transaction::{replace_trees_with_faults, FaultInjection};

/// The runtime-owned folder next to the store, on the live folders' filesystem, that holds the
/// pre-restore archive and the new and old trees while they swap.
#[cfg(board_orange)]
pub(crate) const STAGING_DIR_NAME: &str = "restore";
#[cfg(board_not_orange)]
pub(crate) const STAGING_DIR_NAME: &str = ".octessera-restore";

pub(crate) const EARLIER_RESTORE_UNFINISHED: &str =
    "an earlier restore is still unfinished; restart Octessera to finish it, then restore again";

/// The archive of the live data a restore writes before it changes anything. A failed restore
/// that put the live data back removes it, so it is left only when the live data may have changed.
pub(crate) fn pre_restore_backup_path(staging: &Path, session: &str) -> PathBuf {
    staging.join(format!("octessera-pre-restore-{session}.oct"))
}

/// The live folders a restore replaces.
#[derive(Clone, Copy)]
pub(crate) struct UserDataDirs<'a> {
    pub(crate) store: &'a Path,
    pub(crate) samples: &'a Path,
    pub(crate) recordings: &'a Path,
    pub(crate) screen_recordings: &'a Path,
}

/// Holds `store_lock` only while the trees swap. The confirmed restore has already invalidated
/// every store write, and the caller waited for the one in flight, so the live store does not
/// change while the new trees are built from it; readers only need the lock against a half-swapped
/// tree.
pub(crate) fn restore(
    filesystems: &dyn Filesystems,
    store_lock: &Mutex<()>,
    live: UserDataDirs<'_>,
    session: &str,
    staged: StagedRestore,
) -> Result<(), String> {
    let UserDataDirs {
        store: store_dir,
        samples: samples_dir,
        recordings: recordings_dir,
        screen_recordings: screen_recordings_dir,
    } = live;
    let canonical = user_data_archive::canonical_defaults();
    let (target_system, target_patch) = read_target_pair(store_dir)?;
    let restored = playback_runtime::user_data_bundle::reconstruct_user_data_archive(
        &canonical,
        &target_system,
        &target_patch,
        &staged.bundle.current_state.patch,
        &staged.bundle.default_state.patch,
        &staged.bundle.preferences,
    )?;
    let staging = store_dir
        .parent()
        .ok_or_else(|| "store path has no parent".to_string())?
        .join(STAGING_DIR_NAME);
    fs::create_dir_all(&staging).map_err(io_error)?;
    if recovery::has_leftover_session(
        &staging,
        store_dir,
        samples_dir,
        recordings_dir,
        screen_recordings_dir,
    ) {
        return Err(EARLIER_RESTORE_UNFINISHED.into());
    }
    let backup_path = pre_restore_backup_path(&staging, session);
    if fs::symlink_metadata(&backup_path).is_ok() {
        return Err(format!(
            "pre-restore backup already exists: {}",
            backup_path.display()
        ));
    }
    let backup_skipped_patches = write_pre_restore_backup(
        store_dir,
        samples_dir,
        recordings_dir,
        screen_recordings_dir,
        &backup_path,
        staged.bundle.media_included,
    )?;

    let trees = recovery::session_trees(
        &staging,
        session,
        store_dir,
        samples_dir,
        recordings_dir,
        screen_recordings_dir,
    );
    let [store_tree, samples_tree, recordings_tree, screen_recordings_tree] = &trees;
    let result = (|| {
        let _sd_card = hold_sd_card_lock(filesystems.sd_card_lock_path())?;
        build_store_tree(
            filesystems,
            store_dir,
            &store_tree.new,
            &staged.bundle,
            &restored,
        )?;
        if backup_skipped_patches {
            keep_unarchived_patches(
                filesystems,
                store_dir,
                &store_tree
                    .new
                    .join("backups")
                    .join(format!("pre-restore-{session}")),
            )?;
        }
        build_samples_tree(
            filesystems,
            samples_dir,
            &samples_tree.new,
            &staged,
            staged.bundle.media_included,
        )?;
        build_media_tree(
            filesystems,
            recordings_dir,
            &recordings_tree.new,
            &staged,
            playback_runtime::UserDataMediaKind::Audio,
            staged.bundle.media_included,
        )?;
        build_media_tree(
            filesystems,
            screen_recordings_dir,
            &screen_recordings_tree.new,
            &staged,
            playback_runtime::UserDataMediaKind::Screen,
            staged.bundle.media_included,
        )?;
        let swaps = trees
            .each_ref()
            .map(|tree| (tree.live.as_path(), tree.new.as_path(), tree.old.as_path()));
        sync_new_trees();
        let _store_guard = store_lock
            .lock()
            .map_err(|_| "pi store is unavailable".to_string())?;
        transaction::replace_trees(filesystems, &swaps, samples_dir)
    })();
    let rolled_back_cleanly = trees
        .iter()
        .all(|tree| fs::symlink_metadata(&tree.old).is_err());
    if result.is_ok() {
        prune_pre_restore_archives(&staging, &backup_path);
    } else if rolled_back_cleanly {
        for path in trees.iter().map(|tree| &tree.new) {
            if fs::symlink_metadata(path).is_ok() {
                if let Err(error) = remove_tree_within(filesystems, path, path) {
                    eprintln!(
                        "restore failed and could not remove its staging folder {}: {error}",
                        path.display()
                    );
                }
            }
        }
        let _ = fs::remove_file(&backup_path);
    }
    result
}

/// Puts the new trees on the card before the first live entry moves out, so a power cut during
/// the swap never rolls forward onto files the card hasn't written yet.
fn sync_new_trees() {
    #[cfg(unix)]
    // SAFETY: sync() takes no arguments and only flushes kernel buffers.
    unsafe {
        libc::sync()
    };
}

fn read_target_pair(store_dir: &Path) -> Result<(Value, Value), String> {
    let system = crate::platform_service::load_json(&store_dir.join("system.json"))?
        .ok_or_else(|| "System settings are missing".to_string())?;
    let patch = crate::platform_service::load_json(&crate::platform_service::default_patch_path(
        store_dir,
    ))?
    .ok_or_else(|| "Default patch is missing".to_string())?;
    crate::platform_service::validate_patch_document(store_dir, &patch)?;
    Ok((system, patch))
}

/// Keeps a card insert or transfer from mounting into the samples folder while restore reads and
/// swaps it. Both boards create the lock file at boot, so restore never runs without it.
fn hold_sd_card_lock(path: &Path) -> Result<File, String> {
    let file = File::open(path).map_err(|error| {
        format!(
            "restore could not open the SD card lock {}: {error}",
            path.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: the fd is owned by `file`, which stays open while the lock is held.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(format!(
                "restore could not take the SD card lock: {}",
                io::Error::last_os_error()
            ));
        }
    }
    Ok(file)
}

/// Each restore leaves its pre-restore archive behind; the one just written and the newest other
/// one stay, so a clock running behind older archives cannot prune the latest.
const KEPT_OLDER_PRE_RESTORE_ARCHIVES: usize = 1;

fn prune_pre_restore_archives(staging: &Path, kept: &Path) {
    let Ok(entries) = fs::read_dir(staging) else {
        return;
    };
    let mut archives: Vec<_> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.file_name().to_str().is_some_and(|name| {
                name.starts_with("octessera-pre-restore-") && name.ends_with(".oct")
            })
        })
        .filter_map(|entry| {
            let metadata = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            Some((metadata.modified().ok()?, entry.path()))
        })
        .filter(|(_, path)| path != kept)
        .collect();
    archives.sort_by(|left, right| right.cmp(left));
    for (_, path) in archives.into_iter().skip(KEPT_OLDER_PRE_RESTORE_ARCHIVES) {
        let _ = fs::remove_file(path);
    }
}

/// Holds the live media only when the restore replaces it; a settings-only restore keeps the live
/// media where it is, so only a media restore on a board holding more media than an archive may
/// carry fails here, at confirm time and before anything changes. `true` when the archive had to leave out a damaged patch or preset.
fn write_pre_restore_backup(
    store_dir: &Path,
    samples_dir: &Path,
    recordings_dir: &Path,
    screen_recordings_dir: &Path,
    backup_path: &Path,
    include_media: bool,
) -> Result<bool, String> {
    let result = write_pre_restore_backup_archive(
        store_dir,
        samples_dir,
        recordings_dir,
        screen_recordings_dir,
        backup_path,
        include_media,
    );
    user_data_archive::export_memory::return_export_memory();
    result
}

fn write_pre_restore_backup_archive(
    store_dir: &Path,
    samples_dir: &Path,
    recordings_dir: &Path,
    screen_recordings_dir: &Path,
    backup_path: &Path,
    include_media: bool,
) -> Result<bool, String> {
    let plan = user_data_archive::build_export_plan(
        store_dir,
        samples_dir,
        recordings_dir,
        screen_recordings_dir,
        include_media,
    )?;
    for warning in &plan.warnings {
        eprintln!("Pre-restore backup: {warning}");
    }
    store_files::write_atomically(backup_path, |file| {
        user_data_archive::write_archive(&plan, file)
            .map(|_| ())
            .map_err(io::Error::other)
    })
    .map_err(user_data_archive::io_error)?;
    Ok(!plan.warnings.is_empty())
}

fn build_samples_tree(
    filesystems: &dyn Filesystems,
    old_samples: &Path,
    new_samples: &Path,
    staged: &StagedRestore,
    media_included: bool,
) -> Result<(), String> {
    if let Ok(metadata) = fs::symlink_metadata(old_samples) {
        if metadata.file_type().is_symlink() {
            return Err("sample directory is a symlink".into());
        }
    }
    fs::create_dir_all(new_samples).map_err(io_error)?;
    if !media_included {
        copy_tree_if_present(filesystems, old_samples, old_samples, new_samples, true)?;
    } else if old_samples.is_dir() {
        copy_packaged_samples(filesystems, old_samples, old_samples, new_samples)?;
    }
    copy_staged_media(
        new_samples,
        staged,
        playback_runtime::UserDataMediaKind::Sample,
    )?;
    Ok(())
}

fn build_media_tree(
    filesystems: &dyn Filesystems,
    old_media: &Path,
    new_media: &Path,
    staged: &StagedRestore,
    kind: playback_runtime::UserDataMediaKind,
    media_included: bool,
) -> Result<(), String> {
    if let Ok(metadata) = fs::symlink_metadata(old_media) {
        if metadata.file_type().is_symlink() {
            return Err("media directory is a symlink".into());
        }
    }
    fs::create_dir_all(new_media).map_err(io_error)?;
    if !media_included {
        copy_tree_if_present(filesystems, old_media, old_media, new_media, false)?;
    }
    copy_staged_media(new_media, staged, kind)
}

fn copy_staged_media(
    target: &Path,
    staged: &StagedRestore,
    kind: playback_runtime::UserDataMediaKind,
) -> Result<(), String> {
    for media in &staged.media {
        if media.reference.kind == kind
            && !(kind == playback_runtime::UserDataMediaKind::Sample
                && crate::sample_browser::sd_card_path_requested(&media.reference.id))
        {
            copy_file(&media.path, &target.join(&media.reference.id))?;
        }
    }
    Ok(())
}

fn copy_packaged_samples(
    filesystems: &dyn Filesystems,
    root: &Path,
    current: &Path,
    target: &Path,
) -> Result<(), String> {
    for entry in fs::read_dir(current).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let path = entry.path();
        if filesystems.stays_in_place(root, &path, true)? {
            continue;
        }
        let metadata = fs::symlink_metadata(&path).map_err(io_error)?;
        if metadata.file_type().is_symlink() {
            return Err("sample directory contains a symlink".into());
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|_| "sample path escaped its root".to_string())?;
        let relative = relative
            .to_str()
            .ok_or_else(|| "sample file name is not valid UTF-8".to_string())?
            .replace('\\', "/");
        if metadata.is_dir() {
            copy_packaged_samples(filesystems, root, &path, target)?;
        } else if metadata.is_file() && crate::sample_browser::is_packaged_library_file(&relative) {
            copy_file(&path, &target.join(relative))?;
        }
    }
    Ok(())
}

/// Copies `source` into `target`, leaving out what stays in place below `root` (the SD card).
fn copy_tree_if_present(
    filesystems: &dyn Filesystems,
    root: &Path,
    source: &Path,
    target: &Path,
    holds_library: bool,
) -> Result<(), String> {
    if !source.exists() {
        return Ok(());
    }
    fs::create_dir_all(target).map_err(io_error)?;
    for entry in fs::read_dir(source).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let source_path = entry.path();
        if filesystems.stays_in_place(root, &source_path, holds_library)? {
            continue;
        }
        let target_path = target.join(entry.file_name());
        let metadata = fs::symlink_metadata(&source_path).map_err(io_error)?;
        if metadata.file_type().is_symlink() {
            return Err("protected store contains a symlink".into());
        }
        if metadata.is_dir() {
            copy_tree_if_present(filesystems, root, &source_path, &target_path, holds_library)?;
        } else if metadata.is_file() {
            copy_file(&source_path, &target_path)?;
        }
    }
    Ok(())
}

fn copy_regular_if_present(source: &Path, target: &Path) -> Result<(), String> {
    if !source.exists() {
        return Ok(());
    }
    let metadata = fs::symlink_metadata(source).map_err(io_error)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("protected store entry is unsafe".into());
    }
    copy_file(source, target)
}

fn copy_file(source: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(io_error)?;
    }
    fs::copy(source, target).map_err(io_error)?;
    Ok(())
}

fn io_error(error: io::Error) -> String {
    error.to_string()
}

#[cfg(test)]
mod failure_tests;
