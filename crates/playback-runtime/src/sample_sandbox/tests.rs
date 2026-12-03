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
        "samples/C:/x.wav",
        "samples/C:x.wav",
        "kit/a:b.wav",
    ] {
        assert!(sample_relative_path(path).is_err(), "{path}");
    }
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
