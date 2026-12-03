use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[cfg(not(unix))]
mod path_entries;
#[cfg(unix)]
mod unix_entries;
#[cfg(not(unix))]
use path_entries as entries;
#[cfg(unix)]
use unix_entries as entries;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RuntimeOwner {
    pub(crate) uid: u32,
    pub(crate) gid: u32,
}

impl RuntimeOwner {
    pub(crate) fn current() -> Self {
        entries::current_owner()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RuntimeFileErrorKind {
    Missing,
    Exists,
    Permission,
    Unsafe,
    Oversized,
    Io,
    Published,
}

#[derive(Debug)]
pub(crate) struct RuntimeFileError {
    pub(crate) kind: RuntimeFileErrorKind,
    message: String,
}

impl RuntimeFileError {
    fn new(kind: RuntimeFileErrorKind, message: String) -> Self {
        Self { kind, message }
    }

    fn io(error: std::io::Error, action: &str, path: &Path) -> Self {
        Self::new(
            classify(&error),
            format!("cannot {action} {}: {error}", path.display()),
        )
    }
}

impl std::fmt::Display for RuntimeFileError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl From<RuntimeFileError> for String {
    fn from(error: RuntimeFileError) -> Self {
        error.message
    }
}

fn classify(error: &std::io::Error) -> RuntimeFileErrorKind {
    #[cfg(unix)]
    if matches!(error.raw_os_error(), Some(libc::ELOOP | libc::ENOTDIR)) {
        return RuntimeFileErrorKind::Unsafe;
    }
    match error.kind() {
        std::io::ErrorKind::NotFound => RuntimeFileErrorKind::Missing,
        std::io::ErrorKind::PermissionDenied => RuntimeFileErrorKind::Permission,
        std::io::ErrorKind::AlreadyExists => RuntimeFileErrorKind::Exists,
        _ => RuntimeFileErrorKind::Io,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EntryKind {
    Regular,
    Directory,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct EntryPermissions {
    uid: u32,
    gid: u32,
    mode: u32,
    nlink: u64,
}

/// `permissions` is `None` only on the non-Unix test fallback, which has no owner or mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct EntryMetadata {
    kind: EntryKind,
    size: u64,
    permissions: Option<EntryPermissions>,
}

fn check_entry(
    metadata: EntryMetadata,
    kind: EntryKind,
    owner: RuntimeOwner,
    mode: u32,
) -> Result<(), String> {
    if metadata.kind != kind {
        return Err(format!("is not a {}", kind_label(kind)));
    }
    let Some(permissions) = metadata.permissions else {
        return Ok(());
    };
    if (permissions.uid, permissions.gid) != (owner.uid, owner.gid) {
        return Err(format!(
            "owner {}:{}, expected {}:{}",
            permissions.uid, permissions.gid, owner.uid, owner.gid
        ));
    }
    if permissions.mode != mode {
        return Err(format!(
            "mode {:04o}, expected {mode:04o}",
            permissions.mode
        ));
    }
    if kind == EntryKind::Regular && permissions.nlink != 1 {
        return Err(format!("link count {}, expected 1", permissions.nlink));
    }
    Ok(())
}

fn kind_label(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Regular => "regular file",
        EntryKind::Directory => "directory",
        EntryKind::Other => "special file",
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PublishStage {
    Write,
    Sync,
    Rename,
}

#[cfg(test)]
type PublishFault = fn(&str, PublishStage) -> bool;

#[cfg(test)]
thread_local! {
    static PUBLISH_FAULT: std::cell::Cell<Option<PublishFault>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_publish_fault(fault: PublishFault) {
    PUBLISH_FAULT.with(|value| value.set(Some(fault)));
}

/// A runtime directory with an exact owner and mode, whose files are reached only through
/// its open handle and checked on the open file before use.
pub(crate) struct ValidatedRuntimeDir {
    handle: entries::DirHandle,
    path: PathBuf,
    owner: RuntimeOwner,
}

impl ValidatedRuntimeDir {
    pub(crate) fn open(
        path: &Path,
        owner: RuntimeOwner,
        mode: u32,
    ) -> Result<Self, RuntimeFileError> {
        let handle = entries::open_directory(path)
            .map_err(|error| RuntimeFileError::io(error, "open", path))?;
        let metadata = entries::directory_metadata(&handle)
            .map_err(|error| RuntimeFileError::io(error, "inspect", path))?;
        check_entry(metadata, EntryKind::Directory, owner, mode).map_err(|reason| {
            RuntimeFileError::new(
                RuntimeFileErrorKind::Unsafe,
                format!("{}: {reason}", path.display()),
            )
        })?;
        Ok(Self {
            handle,
            path: path.to_path_buf(),
            owner,
        })
    }

    #[cfg(all(test, unix, board_not_orange))]
    pub(crate) fn owner(&self) -> RuntimeOwner {
        self.owner
    }

    #[cfg(all(test, unix, board_not_orange))]
    pub(crate) fn with_owner(&self, owner: RuntimeOwner) -> Self {
        Self {
            handle: entries::duplicate(&self.handle).expect("duplicate runtime directory handle"),
            path: self.path.clone(),
            owner,
        }
    }

    pub(crate) fn open_file(
        &self,
        name: &str,
        mode: u32,
        writable: bool,
    ) -> Result<File, RuntimeFileError> {
        self.open_checked(name, mode, writable)
            .map(|(file, _)| file)
    }

    fn open_checked(
        &self,
        name: &str,
        mode: u32,
        writable: bool,
    ) -> Result<(File, u64), RuntimeFileError> {
        let file = entries::open_entry(&self.handle, name, writable)
            .map_err(|error| RuntimeFileError::io(error, "open", &self.path.join(name)))?;
        let size = self.check_file(&file, name, mode)?;
        Ok((file, size))
    }

    pub(crate) fn create_file(&self, name: &str, mode: u32) -> Result<File, RuntimeFileError> {
        let file = entries::create_entry(&self.handle, name, mode)
            .map_err(|error| RuntimeFileError::io(error, "create", &self.path.join(name)))?;
        self.check_file(&file, name, mode)?;
        Ok(file)
    }

    pub(crate) fn read(
        &self,
        name: &str,
        mode: u32,
        max: usize,
    ) -> Result<Option<Vec<u8>>, RuntimeFileError> {
        let (file, size) = match self.open_checked(name, mode, false) {
            Ok(opened) => opened,
            Err(error) if error.kind == RuntimeFileErrorKind::Missing => return Ok(None),
            Err(error) => return Err(error),
        };
        let oversized = || {
            RuntimeFileError::new(
                RuntimeFileErrorKind::Oversized,
                format!("{} exceeds {max} bytes", self.path.join(name).display()),
            )
        };
        if size > max as u64 {
            return Err(oversized());
        }
        let mut bytes = Vec::new();
        (&file)
            .take(max as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| RuntimeFileError::io(error, "read", &self.path.join(name)))?;
        if bytes.len() > max {
            return Err(oversized());
        }
        Ok(Some(bytes))
    }

    pub(crate) fn remove(&self, name: &str) -> Result<(), RuntimeFileError> {
        entries::remove_entry(&self.handle, name)
            .map_err(|error| RuntimeFileError::io(error, "remove", &self.path.join(name)))
    }

    /// Writes `bytes` to `temp_name`, then renames it over `name`. Without `replace` an
    /// existing `name` is kept and the result is `Ok(false)`.
    pub(crate) fn publish(
        &self,
        name: &str,
        temp_name: &str,
        mode: u32,
        bytes: &[u8],
        replace: bool,
    ) -> Result<bool, RuntimeFileError> {
        let mut file = self.create_file(temp_name, mode)?;
        let mut temp = PublishTemp {
            directory: self,
            name: temp_name,
            published: false,
        };
        let temp_path = self.path.join(temp_name);
        #[cfg(test)]
        publish_fault(name, PublishStage::Write)?;
        file.write_all(bytes)
            .map_err(|error| RuntimeFileError::io(error, "write", &temp_path))?;
        #[cfg(test)]
        publish_fault(name, PublishStage::Sync)?;
        file.sync_all()
            .map_err(|error| RuntimeFileError::io(error, "sync", &temp_path))?;
        let size = self.check_file(&file, temp_name, mode)?;
        if size != bytes.len() as u64 {
            return Err(RuntimeFileError::new(
                RuntimeFileErrorKind::Unsafe,
                format!(
                    "{}: size {size}, expected {}",
                    temp_path.display(),
                    bytes.len()
                ),
            ));
        }
        drop(file);
        #[cfg(test)]
        publish_fault(name, PublishStage::Rename)?;
        match entries::rename_entry(&self.handle, temp_name, name, replace) {
            Ok(()) => {}
            Err(error) if !replace && error.kind() == std::io::ErrorKind::AlreadyExists => {
                return Ok(false)
            }
            Err(error) => {
                return Err(RuntimeFileError::io(
                    error,
                    "publish",
                    &self.path.join(name),
                ))
            }
        }
        temp.published = true;
        self.sync().map_err(|error| RuntimeFileError {
            kind: RuntimeFileErrorKind::Published,
            ..error
        })?;
        Ok(true)
    }

    pub(crate) fn sync(&self) -> Result<(), RuntimeFileError> {
        entries::sync_directory(&self.handle)
            .map_err(|error| RuntimeFileError::io(error, "sync", &self.path))
    }

    #[cfg(unix)]
    pub(crate) fn entry_names(&self) -> Result<Vec<String>, RuntimeFileError> {
        entries::entry_names(&self.handle)
            .map_err(|error| RuntimeFileError::io(error, "list", &self.path))
    }

    fn check_file(&self, file: &File, name: &str, mode: u32) -> Result<u64, RuntimeFileError> {
        let path = self.path.join(name);
        let metadata = entries::file_metadata(file)
            .map_err(|error| RuntimeFileError::io(error, "inspect", &path))?;
        check_entry(metadata, EntryKind::Regular, self.owner, mode).map_err(|reason| {
            RuntimeFileError::new(
                RuntimeFileErrorKind::Unsafe,
                format!("{}: {reason}", path.display()),
            )
        })?;
        Ok(metadata.size)
    }
}

#[cfg(test)]
fn publish_fault(name: &str, stage: PublishStage) -> Result<(), RuntimeFileError> {
    match PUBLISH_FAULT.with(std::cell::Cell::get) {
        Some(fault) if fault(name, stage) => Err(RuntimeFileError::new(
            RuntimeFileErrorKind::Io,
            format!("injected {stage:?} failure publishing {name}"),
        )),
        _ => Ok(()),
    }
}

struct PublishTemp<'a> {
    directory: &'a ValidatedRuntimeDir,
    name: &'a str,
    published: bool,
}

impl Drop for PublishTemp<'_> {
    fn drop(&mut self) {
        if !self.published {
            let _ = entries::remove_entry(&self.directory.handle, self.name);
        }
    }
}

#[cfg(test)]
mod tests;
