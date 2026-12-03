use super::{EntryKind, EntryMetadata, RuntimeOwner};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

pub(super) struct DirHandle(PathBuf);

pub(super) fn current_owner() -> RuntimeOwner {
    RuntimeOwner { uid: 0, gid: 0 }
}

pub(super) fn open_directory(path: &Path) -> io::Result<DirHandle> {
    fs::symlink_metadata(path)?;
    Ok(DirHandle(path.to_path_buf()))
}

pub(super) fn directory_metadata(directory: &DirHandle) -> io::Result<EntryMetadata> {
    fs::symlink_metadata(&directory.0).map(|metadata| entry_metadata(&metadata))
}

pub(super) fn file_metadata(file: &File) -> io::Result<EntryMetadata> {
    file.metadata().map(|metadata| entry_metadata(&metadata))
}

fn entry_metadata(metadata: &fs::Metadata) -> EntryMetadata {
    let file_type = metadata.file_type();
    let kind = if file_type.is_symlink() {
        EntryKind::Other
    } else if file_type.is_dir() {
        EntryKind::Directory
    } else if file_type.is_file() {
        EntryKind::Regular
    } else {
        EntryKind::Other
    };
    EntryMetadata {
        kind,
        size: metadata.len(),
        permissions: None,
    }
}

pub(super) fn open_entry(directory: &DirHandle, name: &str, writable: bool) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(writable)
        .open(directory.0.join(name))
}

pub(super) fn create_entry(directory: &DirHandle, name: &str, _mode: u32) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(directory.0.join(name))
}

pub(super) fn remove_entry(directory: &DirHandle, name: &str) -> io::Result<()> {
    fs::remove_file(directory.0.join(name))
}

pub(super) fn rename_entry(
    directory: &DirHandle,
    from: &str,
    to: &str,
    replace: bool,
) -> io::Result<()> {
    let to = directory.0.join(to);
    if !replace && fs::symlink_metadata(&to).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(directory.0.join(from), to)
}

pub(super) fn sync_directory(_directory: &DirHandle) -> io::Result<()> {
    Ok(())
}
