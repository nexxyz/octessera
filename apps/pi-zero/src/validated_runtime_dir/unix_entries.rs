use super::{EntryKind, EntryMetadata, EntryPermissions, RuntimeOwner};
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

pub(super) struct DirHandle(File);

pub(super) fn current_owner() -> RuntimeOwner {
    RuntimeOwner {
        // SAFETY: geteuid has no preconditions and cannot fail.
        uid: unsafe { libc::geteuid() },
        // SAFETY: getegid has no preconditions and cannot fail.
        gid: unsafe { libc::getegid() },
    }
}

pub(super) fn open_directory(path: &Path) -> io::Result<DirHandle> {
    let path = c_name(path.as_os_str().as_bytes())?;
    // SAFETY: `path` is a NUL-terminated CString that outlives the call.
    let fd = unsafe {
        libc::open(
            path.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    };
    owned(fd).map(DirHandle)
}

#[cfg(all(test, board_not_orange))]
pub(super) fn duplicate(directory: &DirHandle) -> io::Result<DirHandle> {
    directory.0.try_clone().map(DirHandle)
}

pub(super) fn directory_metadata(directory: &DirHandle) -> io::Result<EntryMetadata> {
    file_metadata(&directory.0)
}

pub(super) fn file_metadata(file: &File) -> io::Result<EntryMetadata> {
    let metadata = file.metadata()?;
    let file_type = metadata.file_type();
    let kind = if file_type.is_file() {
        EntryKind::Regular
    } else if file_type.is_dir() {
        EntryKind::Directory
    } else {
        EntryKind::Other
    };
    Ok(EntryMetadata {
        kind,
        size: metadata.size(),
        permissions: Some(EntryPermissions {
            uid: metadata.uid(),
            gid: metadata.gid(),
            mode: metadata.mode() & 0o7777,
            nlink: metadata.nlink(),
        }),
    })
}

pub(super) fn open_entry(directory: &DirHandle, name: &str, writable: bool) -> io::Result<File> {
    let name = c_name(name.as_bytes())?;
    let access = if writable {
        libc::O_RDWR
    } else {
        libc::O_RDONLY
    };
    // SAFETY: the directory fd is open for this call and `name` is a NUL-terminated CString.
    let fd = unsafe {
        libc::openat(
            directory.0.as_raw_fd(),
            name.as_ptr(),
            access | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY,
        )
    };
    owned(fd)
}

pub(super) fn create_entry(directory: &DirHandle, name: &str, mode: u32) -> io::Result<File> {
    let name = c_name(name.as_bytes())?;
    // SAFETY: the directory fd is open for this call and `name` is a NUL-terminated CString.
    let fd = unsafe {
        libc::openat(
            directory.0.as_raw_fd(),
            name.as_ptr(),
            libc::O_RDWR
                | libc::O_CREAT
                | libc::O_EXCL
                | libc::O_CLOEXEC
                | libc::O_NOFOLLOW
                | libc::O_NOCTTY,
            mode,
        )
    };
    let file = owned(fd)?;
    // SAFETY: the fd is owned by `file`, which is still open here.
    if unsafe { libc::fchmod(file.as_raw_fd(), mode) } != 0 {
        let error = io::Error::last_os_error();
        drop(file);
        // SAFETY: the directory fd is open and `name` is a NUL-terminated CString.
        let _ = unsafe { libc::unlinkat(directory.0.as_raw_fd(), name.as_ptr(), 0) };
        return Err(error);
    }
    Ok(file)
}

pub(super) fn remove_entry(directory: &DirHandle, name: &str) -> io::Result<()> {
    let name = c_name(name.as_bytes())?;
    // SAFETY: the directory fd is open and `name` is a NUL-terminated CString.
    if unsafe { libc::unlinkat(directory.0.as_raw_fd(), name.as_ptr(), 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn rename_entry(
    directory: &DirHandle,
    from: &str,
    to: &str,
    replace: bool,
) -> io::Result<()> {
    let from = c_name(from.as_bytes())?;
    let to = c_name(to.as_bytes())?;
    let fd = directory.0.as_raw_fd();
    let result = if replace {
        // SAFETY: both names are NUL-terminated CStrings and the directory fd is open for the call.
        unsafe { libc::renameat(fd, from.as_ptr(), fd, to.as_ptr()).into() }
    } else {
        // SAFETY: both names are CStrings and the directory fd is open for the call;
        // flag 1 is RENAME_NOREPLACE.
        unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                fd,
                from.as_ptr(),
                fd,
                to.as_ptr(),
                1_u32,
            )
        }
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub(super) fn sync_directory(directory: &DirHandle) -> io::Result<()> {
    directory.0.sync_all()
}

pub(super) fn entry_names(directory: &DirHandle) -> io::Result<Vec<String>> {
    // SAFETY: the fd belongs to the open directory and stays open for this call.
    let duplicate = unsafe { libc::dup(directory.0.as_raw_fd()) };
    if duplicate < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `duplicate` is a fresh directory fd that the returned DIR takes over.
    let dir = unsafe { libc::fdopendir(duplicate) };
    if dir.is_null() {
        let error = io::Error::last_os_error();
        // SAFETY: fdopendir failed, so `duplicate` is still ours and closed exactly once.
        unsafe { libc::close(duplicate) };
        return Err(error);
    }
    // The duplicate shares its read offset with the handle, so an earlier listing left it at the end.
    // SAFETY: `dir` is a non-null DIR from fdopendir.
    unsafe { libc::rewinddir(dir) };
    let mut names = Vec::new();
    let result = loop {
        // SAFETY: errno is this thread's own; readdir reports an error only through it.
        unsafe { *libc::__errno_location() = 0 };
        // SAFETY: `dir` is a non-null DIR from fdopendir, closed only after the loop.
        let entry = unsafe { libc::readdir(dir) };
        if entry.is_null() {
            let error = io::Error::last_os_error();
            break match error.raw_os_error() {
                Some(0) | None => Ok(()),
                _ => Err(error),
            };
        }
        // SAFETY: a non-null readdir entry has a NUL-terminated d_name until the next readdir.
        let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) }.to_string_lossy();
        if name != "." && name != ".." {
            names.push(name.into_owned());
        }
    };
    // SAFETY: `dir` came from fdopendir and is closed exactly once, after its last readdir.
    unsafe { libc::closedir(dir) };
    result.map(|()| names)
}

fn owned(fd: libc::c_int) -> io::Result<File> {
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the caller's open call returned a non-negative fd that nothing else owns.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn c_name(bytes: &[u8]) -> io::Result<CString> {
    CString::new(bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "name contains NUL"))
}
