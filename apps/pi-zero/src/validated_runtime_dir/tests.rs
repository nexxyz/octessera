use super::*;
use std::fs;

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let path = crate::test_temp_dir::unique_temp_path("octessera-runtime-dir");
        fs::create_dir(&path).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        }
        Self(path)
    }

    fn open(&self) -> ValidatedRuntimeDir {
        ValidatedRuntimeDir::open(&self.0, RuntimeOwner::current(), 0o700).unwrap()
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn regular(uid: u32, gid: u32, mode: u32, nlink: u64) -> EntryMetadata {
    EntryMetadata {
        kind: EntryKind::Regular,
        size: 10,
        permissions: Some(EntryPermissions {
            uid,
            gid,
            mode,
            nlink,
        }),
    }
}

#[test]
fn entry_check_rejects_wrong_owner_group_mode_link_count_and_type() {
    let owner = RuntimeOwner { uid: 0, gid: 7 };
    assert!(check_entry(regular(0, 7, 0o640, 1), EntryKind::Regular, owner, 0o640).is_ok());
    for metadata in [
        regular(1, 7, 0o640, 1),
        regular(0, 8, 0o640, 1),
        regular(0, 7, 0o644, 1),
        regular(0, 7, 0o640, 2),
        EntryMetadata {
            kind: EntryKind::Other,
            ..regular(0, 7, 0o640, 1)
        },
    ] {
        assert!(check_entry(metadata, EntryKind::Regular, owner, 0o640).is_err());
    }
    let directory = EntryMetadata {
        kind: EntryKind::Directory,
        ..regular(0, 7, 0o750, 2)
    };
    assert!(check_entry(directory, EntryKind::Directory, owner, 0o750).is_ok());
}

#[test]
fn mode_refusal_names_the_actual_and_expected_mode() {
    let owner = RuntimeOwner { uid: 0, gid: 7 };
    assert_eq!(
        check_entry(regular(0, 7, 0o644, 1), EntryKind::Regular, owner, 0o640),
        Err("mode 0644, expected 0640".into())
    );
}

#[test]
fn publish_replaces_or_keeps_the_target_and_leaves_no_temporary_file() {
    let test = TestDirectory::new();
    let directory = test.open();
    assert!(directory
        .publish("state", ".state.tmp", 0o600, b"one", true)
        .unwrap());
    assert!(directory
        .publish("state", ".state.tmp", 0o600, b"two", true)
        .unwrap());
    assert!(!directory
        .publish("state", ".state.tmp", 0o600, b"three", false)
        .unwrap());
    assert_eq!(directory.read("state", 0o600, 16).unwrap().unwrap(), b"two");
    assert!(!test.0.join(".state.tmp").exists());
}

#[test]
fn read_is_bounded_and_missing_files_read_as_none() {
    let test = TestDirectory::new();
    let directory = test.open();
    assert_eq!(directory.read("state", 0o600, 4).unwrap(), None);
    directory
        .publish("state", ".state.tmp", 0o600, b"12345", true)
        .unwrap();
    assert_eq!(
        directory.read("state", 0o600, 4).unwrap_err().kind,
        RuntimeFileErrorKind::Oversized
    );
}

#[test]
fn injected_publish_failure_removes_the_temporary_file() {
    let test = TestDirectory::new();
    let directory = test.open();
    set_publish_fault(|_, stage| stage == PublishStage::Rename);
    assert!(directory
        .publish("state", ".state.tmp", 0o600, b"one", true)
        .is_err());
    PUBLISH_FAULT.with(|value| value.set(None));
    assert!(fs::read_dir(&test.0).unwrap().next().is_none());
}

#[cfg(unix)]
#[test]
fn symlinked_files_are_unsafe_and_every_listing_sees_every_entry() {
    let test = TestDirectory::new();
    let directory = test.open();
    directory
        .publish("state", ".state.tmp", 0o600, b"one", true)
        .unwrap();
    std::os::unix::fs::symlink(test.0.join("state"), test.0.join("link")).unwrap();
    assert_eq!(
        directory.open_file("link", 0o600, false).unwrap_err().kind,
        RuntimeFileErrorKind::Unsafe
    );
    let mut first = directory.entry_names().unwrap();
    let mut second = directory.entry_names().unwrap();
    first.sort();
    second.sort();
    assert_eq!(first, vec!["link".to_string(), "state".to_string()]);
    assert_eq!(second, first);
}
