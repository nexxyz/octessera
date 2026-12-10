use super::*;
use crate::test_media::wav_bytes;
use realtime_engine::synth::{normalize_audio_config, FxBusSlotConfig};

#[test]
fn pi_uses_shared_audio_normalization_and_preserves_sample_paths() {
    let config = normalize_audio_config(&serde_json::json!({
        "masterVolume": 81,
        "voiceStealingMode": "fixed12",
        "instruments": [{
            "type": "sampler",
            "sample": { "slots": [{ "path": "samples/kick.wav" }] }
        }],
        "mixer": { "buses": [{ "slot3": { "type": "tremolo" }, "pan": 16 }] }
    }))
    .unwrap();

    assert_eq!(config.master_volume, 81.0);
    assert_eq!(
        config.instruments[0].active_sample().unwrap().slots[0],
        Some("samples/kick.wav".into())
    );
    assert!(matches!(
        config.mixer.as_ref().unwrap().buses[0].slots[2],
        FxBusSlotConfig::Config { ref kind, .. } if kind == "tremolo"
    ));
}

#[test]
fn pi_rejects_malformed_fx_slot_payload() {
    let error = normalize_audio_config(&serde_json::json!({
        "instruments": [{ "type": "synth" }],
        "mixer": { "buses": [{ "slot1": { "params": {} }, "pan": 16 }] }
    }))
    .unwrap_err();

    assert!(error.contains("invalid mixer bus 1 slot 1"), "{error}");
}

#[test]
fn pi_sample_paths_remain_host_resolved() {
    let root = temp_dir("sample-paths");
    std::fs::create_dir_all(root.join("kit")).unwrap();
    std::fs::write(root.join("kit").join("kick.wav"), b"wav").unwrap();

    assert!(resolve_sample_path(&root, "kit/kick.wav").is_some());
    assert!(resolve_sample_path(&root, "samples/kit/kick.wav").is_some());
    assert!(resolve_sample_path(&root, r"samples\kit\kick.wav").is_some());
    for path in [
        "../kick.wav",
        "/tmp/kick.wav",
        r"C:\tmp\kick.wav",
        "kit",
        "missing.wav",
        "samples/kit/kick.aiff",
        "samples//kit/kick.wav",
        "samples/C:/kit/kick.wav",
    ] {
        assert!(resolve_sample_path(&root, path).is_none(), "{path}");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn pi_sample_failures_use_shared_typed_facts() {
    let error = SampleLoadError::Unresolved("missing.wav".into());

    assert_eq!(error.code(), playback_runtime::RuntimeErrorCode::NotFound);
    assert_eq!(error.message(), "sample not found: missing.wav");

    let undecodable = SampleLoadError::Undecodable("kick.wav".into());
    assert_eq!(
        undecodable.code(),
        playback_runtime::RuntimeErrorCode::OperationFailed
    );
    assert_eq!(undecodable.message(), "sample decode failed: kick.wav");
}

#[test]
fn a_sample_past_the_decode_limit_is_reported_as_too_long() {
    let root = temp_dir("sample-too-long");
    let mut bytes = wav_bytes();
    let data_bytes = 26_u32 * 1024 * 1024;
    bytes.truncate(44);
    bytes[4..8].copy_from_slice(&(36 + data_bytes).to_le_bytes());
    bytes[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    bytes.resize(44 + data_bytes as usize, 0);
    std::fs::write(root.join("long.wav"), bytes).unwrap();
    let Err(error) = load_sample(&SampleDecodeCache::new(), &root, "samples/long.wav") else {
        panic!("a sample past the decode limit must not load");
    };

    assert_eq!(error, SampleLoadError::TooLong("samples/long.wav".into()));
    assert_eq!(error.message(), "sample too long: samples/long.wav");
    assert_eq!(
        SampleLoadError::path_in_message(&error.message()),
        Some("samples/long.wav")
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_valid_wav_loads_from_the_sample_root() {
    let root = temp_dir("sample-prep-success");
    std::fs::write(root.join("kick.wav"), wav_bytes()).unwrap();

    assert!(load_sample(&SampleDecodeCache::new(), &root, "samples/kick.wav").is_ok());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn missing_or_undecodable_samples_do_not_load() {
    let cache = SampleDecodeCache::new();
    let missing_root = temp_dir("sample-prep-missing-root");
    std::fs::remove_dir_all(&missing_root).unwrap();
    let missing_file_root = temp_dir("sample-prep-missing-file");
    let malformed_root = temp_dir("sample-prep-malformed");
    std::fs::write(malformed_root.join("kick.wav"), b"not a wav").unwrap();

    for (root, error) in [
        (
            &missing_root,
            SampleLoadError::Unresolved("samples/kick.wav".into()),
        ),
        (
            &missing_file_root,
            SampleLoadError::Unresolved("samples/kick.wav".into()),
        ),
        (
            &malformed_root,
            SampleLoadError::Undecodable("samples/kick.wav".into()),
        ),
    ] {
        assert_eq!(
            load_sample(&cache, root, "samples/kick.wav").err(),
            Some(error)
        );
    }
    let _ = std::fs::remove_dir_all(missing_file_root);
    let _ = std::fs::remove_dir_all(malformed_root);
}

#[test]
fn every_library_wav_resolves_from_the_pi_sample_root() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    let root = root.canonicalize().expect("Pi sample fixture root");
    let mut directories = vec![root.clone()];
    let mut resolved_count = 0;
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(directory).expect("sample directory") {
            let path = entry.expect("sample entry").path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            if !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
            {
                continue;
            }
            let relative = path
                .strip_prefix(&root)
                .unwrap()
                .to_str()
                .unwrap()
                .replace('\\', "/");
            let resolved = resolve_sample_path(&root, &format!("samples/{relative}"))
                .expect("library WAV resolves from Pi sample root");
            assert_eq!(resolved, path.canonicalize().unwrap());
            resolved_count += 1;
        }
    }
    assert!(resolved_count > 0);
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = crate::test_temp_dir::unique_temp_path(&format!("octessera-pi-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
