use super::super::*;
use std::fs::File;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::thread;
use std::time::Instant;

mod atomic;
use atomic::atomic_write;
#[cfg(test)]
pub(crate) use atomic::{inject_atomic_failure, AtomicFailure};

mod directory;
use crate::validated_runtime_dir::RuntimeFileErrorKind;
#[cfg(board_not_orange)]
pub(super) use directory::cleanup_temporary_files;
#[cfg(test)]
pub(super) use directory::current_boot_id;
pub(super) use directory::HandoffDirectory;

pub(super) fn open_lock(directory: &HandoffDirectory, create: bool) -> Result<File, String> {
    match directory.dir.open_file(LOCK_NAME, LOCK_MODE, true) {
        Ok(file) => Ok(file),
        Err(error) if create && error.kind == RuntimeFileErrorKind::Missing => {
            Ok(directory.dir.create_file(LOCK_NAME, LOCK_MODE)?)
        }
        Err(error) => Err(format!("cannot open OLED lock: {error}")),
    }
}

pub(super) fn flock(file: &File, nonblocking: bool) -> Result<(), String> {
    let operation = libc::LOCK_EX | if nonblocking { libc::LOCK_NB } else { 0 };
    // SAFETY: the fd is owned by the borrowed `file`, which stays open for the call.
    if unsafe { libc::flock(file.as_raw_fd(), operation) } == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    if nonblocking
        && error
            .raw_os_error()
            .is_some_and(|code| code == libc::EWOULDBLOCK || code == libc::EAGAIN)
    {
        return Err(format!("temporarily unavailable: {error}"));
    }
    Err(error.to_string())
}

pub(super) fn acquire_native_lock(lock: &File) -> Result<(), String> {
    let deadline = Instant::now() + NATIVE_LOCK_TIMEOUT;
    loop {
        match flock(lock, true) {
            Ok(()) => return Ok(()),
            Err(error) if Instant::now() < deadline && error.starts_with("temporarily") => {
                thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(error) => {
                return Err(format!(
                    "OLED handoff lock was not released within 2s: {error}"
                ))
            }
        }
    }
}

pub(super) fn create_or_attach_stop(
    directory: &HandoffDirectory,
    status: &HandoffStatus,
) -> Result<String, String> {
    let request_id = if let Some(request_id) = &status.request_id {
        request_id.clone()
    } else if let Some(existing) = read_stop(directory)? {
        existing.request_id
    } else {
        random_request_id()?
    };
    match write_stop(
        directory,
        &StopRequest {
            boot_id: directory.boot_id.clone(),
            pid: std::process::id(),
            request_id: request_id.clone(),
        },
    )? {
        true => Ok(request_id),
        false => {
            let Some(existing) = read_stop(directory)? else {
                return Err("OLED stop request disappeared after no-clobber publish".into());
            };
            if existing.boot_id != directory.boot_id
                || (status.request_id.is_some() && existing.request_id != request_id)
            {
                return Err("OLED stop request is already claimed".into());
            }
            Ok(existing.request_id)
        }
    }
}

pub(super) fn write_status(
    directory: &HandoffDirectory,
    status: &HandoffStatus,
) -> Result<(), String> {
    let bytes = serde_json::to_vec(&status.json()).map_err(|error| error.to_string())?;
    atomic_write(
        directory,
        STATUS_NAME,
        STATUS_MODE,
        &bytes,
        MAX_STATUS_BYTES,
        false,
    )
    .map(|_| ())
    .map_err(|error| format!("cannot publish OLED handoff {STATUS_NAME}: {error}"))
}

#[cfg(any(test, board_orange))]
pub(super) fn write_fatal(
    directory: &HandoffDirectory,
    fatal: &StartupFatal,
) -> Result<(), String> {
    let _ = open_validated_named(directory, FATAL_NAME, FATAL_MODE)?;
    let bytes = serde_json::to_vec(&fatal.json()).map_err(|error| error.to_string())?;
    atomic_write(
        directory,
        FATAL_NAME,
        FATAL_MODE,
        &bytes,
        MAX_FATAL_BYTES,
        false,
    )
    .map(|_| ())
}

#[cfg(any(test, board_orange))]
pub(super) fn clear_fatal(directory: &HandoffDirectory) -> Result<(), String> {
    let Some(_file) = open_validated_named(directory, FATAL_NAME, FATAL_MODE)? else {
        return Ok(());
    };
    directory.dir.remove(FATAL_NAME)?;
    Ok(directory.dir.sync()?)
}

#[cfg(test)]
pub(super) fn read_fatal(directory: &HandoffDirectory) -> Result<Option<StartupFatal>, String> {
    let Some(bytes) = directory
        .dir
        .read(FATAL_NAME, FATAL_MODE, MAX_FATAL_BYTES)?
    else {
        return Ok(None);
    };
    let fatal = parse_fatal(&bytes)?;
    if fatal.boot_id != directory.boot_id {
        return Err("OLED fatal.json belongs to a different boot".into());
    }
    Ok(Some(fatal))
}

fn write_stop(directory: &HandoffDirectory, request: &StopRequest) -> Result<bool, String> {
    let bytes = serde_json::to_vec(&request.json()).map_err(|error| error.to_string())?;
    atomic_write(
        directory,
        STOP_NAME,
        STOP_MODE,
        &bytes,
        MAX_STOP_BYTES,
        true,
    )
}

pub(super) fn read_status(directory: &HandoffDirectory) -> Result<Option<HandoffStatus>, String> {
    let Some(bytes) = directory
        .dir
        .read(STATUS_NAME, STATUS_MODE, MAX_STATUS_BYTES)?
    else {
        return Ok(None);
    };
    parse_status(&bytes).map(Some)
}

pub(super) fn read_stop(directory: &HandoffDirectory) -> Result<Option<StopRequest>, String> {
    let Some(bytes) = directory.dir.read(STOP_NAME, STOP_MODE, MAX_STOP_BYTES)? else {
        return Ok(None);
    };
    parse_stop(&bytes).map(Some)
}

#[cfg(any(test, board_orange))]
fn open_validated_named(
    directory: &HandoffDirectory,
    name: &str,
    mode: u32,
) -> Result<Option<File>, String> {
    match directory.dir.open_file(name, mode, false) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind == RuntimeFileErrorKind::Missing => Ok(None),
        Err(error) => Err(error.into()),
    }
}

mod contract;
#[cfg(test)]
pub(super) use contract::parse_fatal;
#[cfg(all(test, board_not_orange))]
pub(crate) use contract::parse_status_for_test;
pub(super) use contract::{parse_status, parse_stop, valid_boot_id, valid_request_id};

#[cfg(board_not_orange)]
pub(super) fn cleanup_previous_state(directory: &HandoffDirectory) -> Result<(), String> {
    for (name, mode, max) in [
        (STATUS_NAME, STATUS_MODE, MAX_STATUS_BYTES),
        (STOP_NAME, STOP_MODE, MAX_STOP_BYTES),
    ] {
        let Some(bytes) = directory.dir.read(name, mode, max)? else {
            continue;
        };
        if name == STATUS_NAME {
            let _ = parse_status(&bytes)?;
        } else {
            let _ = parse_stop(&bytes)?;
        }
        directory.dir.remove(name)?;
    }
    Ok(())
}

pub(super) fn random_request_id() -> Result<String, String> {
    let mut bytes = [0_u8; 16];
    File::open("/dev/urandom")
        .map_err(|error| format!("cannot open /dev/urandom: {error}"))?
        .read_exact(&mut bytes)
        .map_err(|error| format!("cannot read /dev/urandom: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
