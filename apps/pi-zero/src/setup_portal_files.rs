use crate::validated_runtime_dir::{RuntimeFileErrorKind, RuntimeOwner, ValidatedRuntimeDir};
use std::path::Path;

pub(crate) use crate::setup_portal_paths::SetupPortalPaths;

const MAX_STATUS_BYTES: usize = 16 * 1024;
const PUBLIC_DIRECTORY_MODE: u32 = 0o750;
const STATUS_MODE: u32 = 0o640;
const REQUEST_DIRECTORY_MODE: u32 = 0o700;
const MARKER_MODE: u32 = 0o600;
const START_TEMP_NAME: &str = ".start.tmp";
const START_CONTENT: &[u8] = b"start\n";

pub(crate) fn read_status_file(
    paths: &SetupPortalPaths,
    expected_uid: u32,
    expected_gid: u32,
) -> Result<Option<Vec<u8>>, RuntimeFileErrorKind> {
    let owner = RuntimeOwner {
        uid: expected_uid,
        gid: expected_gid,
    };
    let directory = ValidatedRuntimeDir::open(&paths.public, owner, PUBLIC_DIRECTORY_MODE)
        .map_err(|error| error.kind)?;
    directory
        .read(file_name(&paths.current)?, STATUS_MODE, MAX_STATUS_BYTES)
        .map_err(|error| error.kind)
}

pub(crate) fn create_request_marker(path: &Path) -> Result<(), RuntimeFileErrorKind> {
    let (directory, name) = request_directory(path)?;
    match directory.open_file(name, MARKER_MODE, false) {
        Ok(_) => return Err(RuntimeFileErrorKind::Exists),
        Err(error) if error.kind != RuntimeFileErrorKind::Missing => return Err(error.kind),
        Err(_) => {}
    }
    match directory.remove(START_TEMP_NAME) {
        Err(error) if error.kind != RuntimeFileErrorKind::Missing => return Err(error.kind),
        _ => {}
    }
    match directory.publish(name, START_TEMP_NAME, MARKER_MODE, START_CONTENT, false) {
        Ok(true) => Ok(()),
        Ok(false) => Err(RuntimeFileErrorKind::Exists),
        Err(error) => Err(error.kind),
    }
}

pub(crate) fn create_stop_marker(path: &Path) -> Result<(), RuntimeFileErrorKind> {
    let (directory, name) = request_directory(path)?;
    match directory.create_file(name, MARKER_MODE) {
        Ok(_) => Ok(()),
        Err(error) if error.kind == RuntimeFileErrorKind::Exists => Ok(()),
        Err(error) => Err(error.kind),
    }
}

pub(crate) fn remove_stop_marker(path: &Path) -> Result<(), RuntimeFileErrorKind> {
    let (directory, name) = request_directory(path)?;
    match directory.remove(name) {
        Err(error) if error.kind != RuntimeFileErrorKind::Missing => Err(error.kind),
        _ => Ok(()),
    }
}

fn request_directory(path: &Path) -> Result<(ValidatedRuntimeDir, &str), RuntimeFileErrorKind> {
    let parent = path.parent().ok_or(RuntimeFileErrorKind::Unsafe)?;
    let directory =
        ValidatedRuntimeDir::open(parent, RuntimeOwner::current(), REQUEST_DIRECTORY_MODE)
            .map_err(|error| error.kind)?;
    Ok((directory, file_name(path)?))
}

fn file_name(path: &Path) -> Result<&str, RuntimeFileErrorKind> {
    path.file_name()
        .and_then(|name| name.to_str())
        .ok_or(RuntimeFileErrorKind::Unsafe)
}
