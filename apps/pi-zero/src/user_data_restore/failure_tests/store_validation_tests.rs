use super::*;

fn snapshot_tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut snapshot = Vec::new();
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        let metadata = fs::symlink_metadata(&path).unwrap();
        if metadata.is_dir() {
            snapshot.push((path.strip_prefix(root).unwrap().to_path_buf(), None));
            snapshot.extend(
                snapshot_tree(&path)
                    .into_iter()
                    .map(|(child, bytes)| (path.strip_prefix(root).unwrap().join(child), bytes)),
            );
        } else {
            snapshot.push((
                path.strip_prefix(root).unwrap().to_path_buf(),
                Some(fs::read(path).unwrap()),
            ));
        }
    }
    snapshot.sort_by(|left, right| left.0.cmp(&right.0));
    snapshot
}

#[test]
fn restore_rejects_invalid_target_stores_without_mutation() {
    for invalid in [
        "system-only",
        "patch-only",
        "malformed-system",
        "malformed-patch",
    ] {
        let fixture = Fixture::new(invalid);
        match invalid {
            "system-only" => {
                fs::remove_file(crate::platform_service::default_patch_path(&fixture.store))
                    .unwrap();
            }
            "patch-only" => {
                fs::remove_file(fixture.store.join("system.json")).unwrap();
            }
            "malformed-system" => {
                fs::write(fixture.store.join("system.json"), b"{").unwrap();
            }
            "malformed-patch" => {
                fs::write(
                    crate::platform_service::default_patch_path(&fixture.store),
                    b"{",
                )
                .unwrap();
            }
            _ => unreachable!(),
        }

        let original = snapshot_tree(&fixture.root);
        let session = format!("invalid-{invalid}");
        assert!(fixture.restore(&session, false).is_err(), "{invalid}");
        assert_eq!(snapshot_tree(&fixture.root), original, "{invalid}");
        assert!(
            !fixture
                .staging
                .join(format!("octessera-pre-restore-{session}.oct"))
                .exists(),
            "{invalid}"
        );
    }
}

#[test]
fn a_damaged_preset_the_pre_restore_archive_skips_is_kept_raw_in_backups() {
    let fixture = Fixture::new("damaged-preset");
    let damaged = crate::platform_service::preset_patch_path(&fixture.store, "Broken").unwrap();
    fs::write(&damaged, b"{ not a patch").unwrap();
    let current = fs::read(crate::platform_service::current_patch_path(&fixture.store)).unwrap();

    fixture.restore("damaged-preset", false).unwrap();

    let kept = fixture.store.join("backups/pre-restore-damaged-preset");
    assert_eq!(
        fs::read(kept.join("patches/Broken.json")).unwrap(),
        b"{ not a patch"
    );
    assert_eq!(fs::read(kept.join("current.json")).unwrap(), current);
    assert!(!damaged.exists());
    assert_eq!(
        fs::read(fixture.store.join("backups/live.json")).unwrap(),
        b"live backup"
    );

    fixture.restore("after-damaged-preset", false).unwrap();
    assert!(kept.join("patches/Broken.json").is_file());
    assert!(!fixture
        .store
        .join("backups/pre-restore-after-damaged-preset")
        .exists());
}

#[test]
fn a_restore_skips_set_aside_named_entries_that_are_not_files() {
    let fixture = Fixture::new("aside-dir");
    let directory = fixture.store.join("system.json.broken-20261201-101500");
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("inner.txt"), b"inner").unwrap();

    fixture.restore("aside-dir", false).unwrap();

    assert!(!fixture
        .store
        .join("system.json.broken-20261201-101500")
        .exists());
}

#[test]
fn a_restore_keeps_the_files_a_store_repair_set_aside() {
    let fixture = Fixture::new("kept-aside");
    let kept = [
        "system.json.broken-20261201-101500",
        "default.patch.json.broken-20261201-101500",
        "system.json.pre-reset-20261202-090000",
    ];
    for name in kept {
        fs::write(fixture.store.join(name), name.as_bytes()).unwrap();
    }

    fixture.restore("kept-aside", false).unwrap();

    for name in kept {
        assert_eq!(fs::read(fixture.store.join(name)).unwrap(), name.as_bytes());
    }
    assert!(!fixture.store.join("live-marker.txt").exists());
}
