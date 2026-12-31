use super::*;
use std::fs;
use std::path::PathBuf;

impl ExportPlan {
    fn bundle(&self) -> UserDataBundle {
        decode_user_data_bundle(&self.bundle_bytes, &canonical_defaults()).unwrap()
    }
}

fn root(name: &str) -> PathBuf {
    let root = crate::test_temp_dir::unique_temp_path(&format!("octessera-user-data-{name}"));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn dirs<'a>(
    store: &'a Path,
    samples: &'a Path,
    recordings: &'a Path,
    screen_recordings: &'a Path,
) -> UserDataDirs<'a> {
    UserDataDirs {
        store,
        samples,
        recordings,
        screen_recordings,
    }
}

fn write_split_store(store: &Path, full: &Value) {
    let documents = playback_runtime::split_system_patch_documents(full).unwrap();
    fs::write(
        store.join("system.json"),
        serde_json::to_vec(&documents.system).unwrap(),
    )
    .unwrap();
    fs::write(
        crate::platform_service::default_patch_path(store),
        serde_json::to_vec(&documents.patch).unwrap(),
    )
    .unwrap();
    fs::write(
        crate::platform_service::current_patch_path(store),
        serde_json::to_vec(&documents.patch).unwrap(),
    )
    .unwrap();
}

#[test]
fn export_preserves_exact_names_and_optional_custom_samples() {
    let root = root("export");
    let store = root.join("store");
    let samples = root.join("samples");
    let recordings = root.join("recordings");
    let screen_recordings = root.join("screen-recordings");
    fs::create_dir_all(store.join("patches")).unwrap();
    fs::create_dir_all(&samples).unwrap();
    fs::create_dir_all(&recordings).unwrap();
    fs::create_dir_all(&screen_recordings).unwrap();
    let defaults = canonical_defaults();
    write_split_store(&store, &defaults);
    let patch = playback_runtime::split_system_patch_documents(&defaults)
        .unwrap()
        .patch;
    fs::write(
        store.join("patches").join("Soft Kit 01.json"),
        serde_json::to_vec(&patch).unwrap(),
    )
    .unwrap();
    fs::write(samples.join("My Kick.wav"), b"custom sample").unwrap();
    fs::write(recordings.join("take.wav"), b"audio recording").unwrap();
    fs::write(screen_recordings.join("screen.webm"), b"screen recording").unwrap();

    let without_media = build_export_plan(
        dirs(&store, &samples, &recordings, &screen_recordings),
        false,
    )
    .unwrap();
    assert_eq!(
        without_media.bundle().presets[0].display_name,
        "Soft Kit 01"
    );
    assert!(!without_media.bundle().media_included);
    assert!(without_media.media.is_empty());

    let with_media = build_export_plan(
        dirs(&store, &samples, &recordings, &screen_recordings),
        true,
    )
    .unwrap();
    let with_media_bundle = with_media.bundle();
    let sample = with_media_bundle
        .media
        .iter()
        .find(|media| media.kind == UserDataMediaKind::Sample)
        .unwrap();
    assert_eq!(sample.display_name, "My Kick.wav");
    assert_eq!(sample.size, b"custom sample".len() as u64);
    assert_eq!(with_media.media.len(), 3);
    assert!(with_media
        .bundle()
        .media
        .iter()
        .any(|media| media.kind == UserDataMediaKind::Audio && media.id == "take.wav"));
    assert!(with_media
        .bundle()
        .media
        .iter()
        .any(|media| media.kind == UserDataMediaKind::Screen && media.id == "screen.webm"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn export_composes_split_documents_before_portable_patch_and_preferences() {
    let root = root("split-export");
    let store = root.join("store");
    fs::create_dir_all(&store).unwrap();
    let mut full = canonical_defaults();
    full["runtimeConfig"]["displayBrightness"] = serde_json::json!(8);
    full["runtimeConfig"]["midi"]["inId"] = serde_json::json!("local-midi-in");
    full["runtimeConfig"]["midi"]["outId"] = serde_json::json!("local-midi-out");
    full["runtimeConfig"]["usb"]["dataRole"] = serde_json::json!("host");
    full["runtimeConfig"]["audioOutputs"]["usb"] = serde_json::json!(false);
    full["runtimeConfig"]["instruments"][0]["sample"]["assignments"] =
        serde_json::json!([{ "level": null, "sampleSlot": 5, "x": 6, "y": 1 }]);
    let mut current = full.clone();
    current["runtimeConfig"]["instruments"][0]["sample"]["assignments"] =
        serde_json::json!([{ "level": null, "sampleSlot": 3, "x": 2, "y": 4 }]);
    let default_documents = playback_runtime::split_system_patch_documents(&full).unwrap();
    let current_documents = playback_runtime::split_system_patch_documents(&current).unwrap();
    let system = default_documents.system;
    let default_patch = default_documents.patch;
    let current_patch = current_documents.patch;
    fs::write(
        store.join("system.json"),
        serde_json::to_vec(&system).unwrap(),
    )
    .unwrap();
    fs::write(
        crate::platform_service::default_patch_path(&store),
        serde_json::to_vec(&default_patch).unwrap(),
    )
    .unwrap();
    fs::write(
        crate::platform_service::current_patch_path(&store),
        serde_json::to_vec(&current_patch).unwrap(),
    )
    .unwrap();

    let plan = build_export_plan(
        dirs(
            &store,
            &root.join("samples"),
            &root.join("recordings"),
            &root.join("screen-recordings"),
        ),
        false,
    )
    .unwrap();
    let bundle = plan.bundle();
    let archived = &bundle.current_state.patch;
    assert_eq!(archived["kind"], "octessera.patch");
    assert_eq!(
        archived["runtimeConfig"]["instruments"][0]["sample"]["assignments"][0]["sampleSlot"],
        3
    );
    assert!(archived["runtimeConfig"]["midi"].get("inId").is_none());
    assert!(archived["runtimeConfig"]["midi"].get("outId").is_none());
    assert_eq!(bundle.preferences.values["displayBrightness"], 8);
    assert!(!bundle.preferences.values.contains_key("midi"));
    assert!(!bundle.preferences.values.contains_key("usb"));
    assert!(!bundle.preferences.values.contains_key("audioOutputs"));
    assert_eq!(
        bundle.default_state.patch["runtimeConfig"]["instruments"][0]["sample"]["assignments"][0]
            ["sampleSlot"],
        5
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn export_refuses_partial_and_malformed_store_documents() {
    let root = root("invalid-split-export");
    let store = root.join("store");
    fs::create_dir_all(&store).unwrap();
    let samples = root.join("samples");
    let recordings = root.join("recordings");
    let screen = root.join("screen");
    assert!(build_export_plan(dirs(&store, &samples, &recordings, &screen), false).is_err());

    let documents = playback_runtime::split_system_patch_documents(&canonical_defaults()).unwrap();
    fs::write(
        store.join("system.json"),
        serde_json::to_vec(&documents.system).unwrap(),
    )
    .unwrap();
    fs::write(crate::platform_service::default_patch_path(&store), b"{").unwrap();
    assert!(build_export_plan(dirs(&store, &samples, &recordings, &screen), false).is_err());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn archive_round_trip_stages_media_and_rejects_mutation_on_invalid_archive() {
    let root = root("stage");
    let store = root.join("store");
    let samples = root.join("samples");
    let recordings = root.join("recordings");
    let screen_recordings = root.join("screen-recordings");
    fs::create_dir_all(store.join("patches")).unwrap();
    fs::create_dir_all(&samples).unwrap();
    write_split_store(&store, &canonical_defaults());
    fs::write(samples.join("User.wav"), b"sample bytes").unwrap();
    let plan = build_export_plan(
        dirs(&store, &samples, &recordings, &screen_recordings),
        true,
    )
    .unwrap();
    let archive_path = root.join("bundle.oct");
    let mut archive = File::create(&archive_path).unwrap();
    write_archive(&plan, &mut archive).unwrap();
    archive.sync_all().unwrap();
    let staged = stage_archive(&archive_path, &root.join("stage")).unwrap();
    assert_eq!(staged.bundle.media[0].id, "User.wav");
    assert_eq!(fs::read(&staged.media[0].path).unwrap(), b"sample bytes");

    fs::write(&archive_path, b"not an archive").unwrap();
    let original = fs::read(staged.media[0].path.clone()).unwrap();
    assert!(stage_archive(&archive_path, &root.join("bad-stage")).is_err());
    assert_eq!(fs::read(staged.media[0].path.clone()).unwrap(), original);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn foldered_custom_samples_keep_their_relative_paths_through_an_archive() {
    let root = root("foldered");
    let store = root.join("store");
    let samples = root.join("samples");
    let recordings = root.join("recordings");
    let screen_recordings = root.join("screen-recordings");
    fs::create_dir_all(store.join("patches")).unwrap();
    fs::create_dir_all(samples.join("Mine/Kicks")).unwrap();
    fs::create_dir_all(samples.join("Drum/kick")).unwrap();
    fs::create_dir_all(samples.join("sd-card")).unwrap();
    fs::write(samples.join("Drum/kick/Factory.wav"), b"factory").unwrap();
    fs::write(samples.join("sd-card/Card.wav"), b"card").unwrap();
    write_split_store(&store, &canonical_defaults());
    fs::write(samples.join("Mine/Kicks/Deep.wav"), b"deep kick").unwrap();
    let plan = build_export_plan(
        dirs(&store, &samples, &recordings, &screen_recordings),
        true,
    )
    .unwrap();
    let archive_path = root.join("bundle.oct");
    let mut archive = File::create(&archive_path).unwrap();
    write_archive(&plan, &mut archive).unwrap();
    archive.sync_all().unwrap();

    let staged = stage_archive(&archive_path, &root.join("stage")).unwrap();
    assert_eq!(
        staged.bundle.media.len(),
        1,
        "factory and SD2 files stay out"
    );
    assert_eq!(staged.bundle.media[0].id, "Mine/Kicks/Deep.wav");
    assert_eq!(fs::read(&staged.media[0].path).unwrap(), b"deep kick");

    fs::create_dir_all(samples.join("a/b/c/d")).unwrap();
    fs::write(samples.join("a/b/c/d/Too Deep.wav"), b"x").unwrap();
    assert!(build_export_plan(
        dirs(&store, &samples, &recordings, &screen_recordings),
        true
    )
    .is_err());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn export_leaves_out_a_take_still_being_recorded() {
    let root = root("partial-take");
    let recordings = root.join("recordings");
    fs::create_dir_all(&recordings).unwrap();
    fs::write(recordings.join("take.wav"), b"done").unwrap();
    fs::write(recordings.join("take-1.partial.wav"), b"growing").unwrap();
    fs::write(recordings.join("take-2.partial.avi"), b"growing").unwrap();

    let media = directory_media(&recordings, UserDataMediaKind::Audio, "audio recording").unwrap();

    let ids: Vec<_> = media
        .iter()
        .map(|media| media.reference.id.as_str())
        .collect();
    assert_eq!(ids, ["take.wav"]);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn audio_media_stages_separately_from_samples() {
    let root = root("future-media");
    let empty_sha256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let reference = UserDataMediaReference {
        id: "take.wav".into(),
        kind: UserDataMediaKind::Audio,
        display_name: "take.wav".into(),
        size: 0,
        sha256: empty_sha256.into(),
    };
    let bundle = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "raspberry-pi-zero-2w".into(),
            runtime_version: "test".into(),
        },
        Vec::new(),
        UserDataMusicalState {
            patch: canonical_defaults(),
        },
        UserDataMusicalState {
            patch: canonical_defaults(),
        },
        playback_runtime::UserPreferenceDelta::empty(),
        true,
        vec![reference],
        &canonical_defaults(),
    )
    .unwrap();
    let media_path = root.join("take.wav");
    fs::write(&media_path, b"").unwrap();
    let archive_path = root.join("future.oct");
    let mut archive = File::create(&archive_path).unwrap();
    write_archive(
        &ExportPlan {
            bundle_bytes: encode_user_data_bundle(&bundle).unwrap(),
            media: vec![MediaFile {
                reference: UserDataMediaReference {
                    id: "take.wav".into(),
                    kind: UserDataMediaKind::Audio,
                    display_name: "take.wav".into(),
                    size: 0,
                    sha256: empty_sha256.into(),
                },
                path: media_path,
            }],
            warnings: Vec::new(),
        },
        &mut archive,
    )
    .unwrap();
    archive.sync_all().unwrap();
    let staged = stage_archive(&archive_path, &root.join("stage")).unwrap();
    assert_eq!(staged.media[0].reference.kind, UserDataMediaKind::Audio);
    assert_eq!(
        staged.media[0].path.parent().unwrap().file_name().unwrap(),
        "audio"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn packaged_library_folders_match_the_bundled_sample_tree() {
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    for entry in fs::read_dir(bundled).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        if entry.file_type().unwrap().is_dir() && name != "upstream" {
            assert!(
                crate::sample_browser::is_packaged_library_file(&format!("{name}/x.wav")),
                "{name} is bundled but treated as a custom folder"
            );
        }
    }
    assert!(!crate::sample_browser::is_packaged_library_file(
        "Mine/x.wav"
    ));
    assert!(!crate::sample_browser::is_packaged_library_file("Top.wav"));
}

#[test]
fn export_skips_unreadable_patches_and_presets_with_warnings() {
    let root = root("corrupt-store-export");
    let store = root.join("store");
    fs::create_dir_all(store.join("patches")).unwrap();
    let defaults = canonical_defaults();
    write_split_store(&store, &defaults);
    let patch = playback_runtime::split_system_patch_documents(&defaults)
        .unwrap()
        .patch;
    fs::write(
        store.join("patches").join("Good.json"),
        serde_json::to_vec(&patch).unwrap(),
    )
    .unwrap();
    fs::write(store.join("patches").join("Broken.json"), b"{").unwrap();
    fs::write(crate::platform_service::current_patch_path(&store), b"{").unwrap();
    fs::write(crate::platform_service::recovery_patch_path(&store), b"[").unwrap();

    let plan = build_export_plan(
        dirs(
            &store,
            &root.join("samples"),
            &root.join("recordings"),
            &root.join("screen-recordings"),
        ),
        false,
    )
    .unwrap();

    let plan_bundle = plan.bundle();
    let names = plan_bundle
        .presets
        .iter()
        .map(|preset| preset.display_name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(names, ["Good"]);
    assert_eq!(
        plan_bundle.current_state.patch,
        plan_bundle.default_state.patch
    );
    assert_eq!(plan.warnings.len(), 3, "{:?}", plan.warnings);
    assert!(plan.warnings[0].starts_with("current patch skipped: "));
    assert!(plan.warnings[1].starts_with("recovery patch skipped: "));
    assert!(plan.warnings[2].starts_with("preset `Broken` skipped: "));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn every_released_store_exports_and_stages_back_equal() {
    let released = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/playback-runtime/tests/fixtures/saved_stores");
    for version in fs::read_dir(&released).unwrap() {
        let version = version.unwrap().path();
        let name = version.file_name().unwrap().to_string_lossy().into_owned();
        let root = root(&format!("released-{name}"));
        let store = root.join("store");
        fs::create_dir_all(store.join("patches")).unwrap();
        fs::copy(version.join("system.json"), store.join("system.json")).unwrap();
        let default_source = version.join("default.patch.json");
        let current_source = if name == "v0.9.8" {
            version.join("patches/MT_Pan.json")
        } else {
            default_source.clone()
        };
        fs::copy(
            &default_source,
            crate::platform_service::default_patch_path(&store),
        )
        .unwrap();
        fs::copy(
            &current_source,
            crate::platform_service::current_patch_path(&store),
        )
        .unwrap();
        let mut stems = Vec::new();
        if let Ok(files) = fs::read_dir(version.join("patches")) {
            for file in files.map(|file| file.unwrap().path()) {
                fs::copy(&file, store.join("patches").join(file.file_name().unwrap())).unwrap();
                stems.push(file.file_stem().unwrap().to_string_lossy().into_owned());
            }
        }
        stems.sort();
        let plan = build_export_plan(
            dirs(
                &store,
                &root.join("samples"),
                &root.join("recordings"),
                &root.join("screen-recordings"),
            ),
            false,
        )
        .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(plan.warnings.is_empty(), "{name}: {:?}", plan.warnings);
        let bundle = plan.bundle();
        let names = bundle
            .presets
            .iter()
            .map(|preset| preset.display_name.clone())
            .collect::<Vec<_>>();
        assert_eq!(names, stems, "{name}");
        let source: Value = serde_json::from_slice(&fs::read(&default_source).unwrap()).unwrap();
        for key in ["/runtimeConfig/transport/bpm", "/kind"] {
            assert_eq!(
                bundle.default_state.patch.pointer(key),
                source.pointer(key),
                "{name}: {key}"
            );
        }
        if name == "v0.9.8" {
            let pan = bundle
                .presets
                .iter()
                .find(|preset| preset.display_name == "MT_Pan")
                .unwrap();
            assert_eq!(bundle.current_state.patch, pan.patch);
            assert_ne!(bundle.current_state.patch, bundle.default_state.patch);
        }
        assert_eq!(encode_user_data_bundle(&bundle).unwrap(), plan.bundle_bytes);
        let archive = root.join("export.oct");
        write_archive(&plan, &mut File::create(&archive).unwrap()).unwrap();
        let staged = stage_archive(&archive, &root.join("stage")).unwrap();
        assert_eq!(staged.bundle, bundle, "{name}");
        let _ = fs::remove_dir_all(root);
    }
}

struct FullDisk;

impl Write for FullDisk {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(io::ErrorKind::StorageFull))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_full_disk_while_staging_media_reports_storage_full() {
    let mut payload: &[u8] = b"sample bytes";

    let error = copy_hashed(&mut payload, &mut FullDisk, 12).unwrap_err();

    assert_eq!(error, ArchiveError::StorageFull);
    assert_eq!(error.to_string(), "storage is full");
    assert_eq!(
        io_error(io::Error::from(io::ErrorKind::PermissionDenied)).to_string(),
        "permission denied"
    );
}
