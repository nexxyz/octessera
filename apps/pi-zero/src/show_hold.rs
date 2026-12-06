//! System > Live Show Mode and Connections > Wi-Fi: the runtime records both board
//! switches as files that root's `octessera-show-hold-apply` acts on. The show
//! file holds the show's length, not a wall-clock expiry: root counts it down on
//! the monotonic clock across reboots and removes the file when the show is
//! over. While it exists, fstrim, logrotate, tmpfiles-clean (and the Raspberry
//! network logger) are skipped and the radio is blocked; the Wi-Fi switch turns
//! NetworkManager's radio off until it is turned back on. The two are
//! independent: a show never changes the Wi-Fi switch.

use std::path::Path;
use std::time::Duration;

const HOLD_FILE: &str = "/var/lib/octessera/show-hold/length";
const WIFI_OFF_FILE: &str = "/var/lib/octessera/show-hold/wifi-off";
const HOLD_DURATION: Duration = Duration::from_secs(48 * 60 * 60);

pub(crate) fn set_hold(active: bool) -> Result<(), String> {
    set_hold_at(Path::new(HOLD_FILE), active)
}

pub(crate) fn set_wifi_enabled(enabled: bool) -> Result<(), String> {
    set_wifi_enabled_at(Path::new(WIFI_OFF_FILE), enabled)
}

fn set_wifi_enabled_at(path: &Path, enabled: bool) -> Result<(), String> {
    if enabled {
        remove_if_present(path)
    } else {
        replace_file(path, "off\n")
    }
}

/// Writes `contents` to a temporary file beside `path` and renames it over `path`, so a reader
/// sees the old file or the new one whole, never one emptied for the write; the rename still
/// wakes the path unit watching `path`.
fn replace_file(path: &Path, contents: &str) -> Result<(), String> {
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, contents)
        .and_then(|()| std::fs::rename(&temporary, path))
        .map_err(|error| error.to_string())
}

fn remove_if_present(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
        _ => Ok(()),
    }
}

fn set_hold_at(path: &Path, active: bool) -> Result<(), String> {
    if !active {
        return remove_if_present(path);
    }
    replace_file(path, &format!("{}\n", HOLD_DURATION.as_secs()))
}

#[cfg(test)]
mod tests {
    use super::{set_hold_at, set_wifi_enabled_at};

    #[test]
    fn hold_writes_the_show_length_and_release_removes_it() {
        let dir = std::env::temp_dir().join(format!("octessera-show-hold-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("length");

        set_hold_at(&path, true).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "172800\n");
        set_hold_at(&path, false).unwrap();
        assert!(!path.exists());
        set_hold_at(&path, false).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A Start replaces the show file whole, so the apply script, reading it at any moment,
    /// sees the old length or the new one, never a file emptied for the write: the old file
    /// keeps its contents and no temporary file is left behind.
    #[test]
    fn hold_replaces_the_show_file_whole() {
        let dir =
            std::env::temp_dir().join(format!("octessera-show-hold-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, old) = (dir.join("length"), dir.join("old"));
        std::fs::write(&old, "3600\n").unwrap();
        std::fs::hard_link(&old, &path).unwrap();

        set_hold_at(&path, true).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "172800\n");
        assert_eq!(std::fs::read_to_string(&old).unwrap(), "3600\n");
        let mut names = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        names.sort();
        assert_eq!(names, ["length", "old"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wifi_off_writes_the_switch_and_on_removes_it() {
        let dir =
            std::env::temp_dir().join(format!("octessera-wifi-switch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wifi-off");

        set_wifi_enabled_at(&path, false).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "off
"
        );
        set_wifi_enabled_at(&path, true).unwrap();
        assert!(!path.exists());
        set_wifi_enabled_at(&path, true).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
