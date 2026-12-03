use super::*;

#[test]
fn relative_paths_refuse_absolute_drive_and_parent_traversal() {
    for path in [
        "../x",
        "a/../x",
        "/abs",
        r"\abs",
        r"C:\samples",
        "C:/samples",
    ] {
        assert!(sample_relative_path(path).is_err(), "{path}");
    }
}

#[cfg(windows)]
#[test]
fn windows_refuses_a_colon_in_any_part() {
    for path in ["samples/C:/x.wav", "samples/C:x.wav", "kit/a:b.wav"] {
        assert!(sample_relative_path(path).is_err(), "{path}");
    }
}

#[cfg(not(windows))]
#[test]
fn a_colon_name_resolves_off_windows() {
    let root = std::env::temp_dir().join(format!("octessera-colon-{}", std::process::id()));
    fs::create_dir_all(root.join("a:kit")).unwrap();
    fs::write(root.join("a:kit").join("b:c.wav"), b"wav").unwrap();
    let relative = sample_relative_path("samples/a:kit/b:c.wav").unwrap();
    assert_eq!(relative, "samples/a:kit/b:c.wav");
    assert!(contained_sample_file(&root, sample_root_relative(&relative)).is_some());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn relative_paths_refuse_empty_parts() {
    for path in ["samples//x.wav", r"a\\b", "a//b/"] {
        assert!(sample_relative_path(path).is_err(), "{path}");
    }
}

#[test]
fn relative_paths_normalize_separators_dots_and_a_trailing_slash() {
    assert_eq!(sample_relative_path(r"a\b\c").unwrap(), "a/b/c");
    assert_eq!(sample_relative_path(" ./a/./b/ ").unwrap(), "a/b");
    assert_eq!(sample_relative_path("").unwrap(), "");
}

#[test]
fn the_library_prefix_names_the_sample_root() {
    assert_eq!(sample_root_relative("samples"), "");
    assert_eq!(
        sample_root_relative("samples/Drum/kick.wav"),
        "Drum/kick.wav"
    );
    assert_eq!(sample_root_relative("Drum/kick.wav"), "Drum/kick.wav");
    assert_eq!(
        sample_root_relative("samplesx/kick.wav"),
        "samplesx/kick.wav"
    );
}

#[test]
fn folders_sort_first_then_names_without_case() {
    let entry = |name: &str, is_dir| SampleEntry {
        name: name.into(),
        path: name.into(),
        is_dir,
    };
    let mut entries = vec![
        entry("b.wav", false),
        entry("Zed", true),
        entry("A.WAV", false),
        entry("alpha", true),
    ];
    sort_sample_entries(&mut entries);
    let names: Vec<_> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["alpha", "Zed", "A.WAV", "b.wav"]);
}
