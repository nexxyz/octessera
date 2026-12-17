use super::*;
use serde_json::{json, Value};

mod archive_reconstruction_tests;
mod canonical_defaults_tests;
mod encoding_tests;
mod limits_tests;
mod preference_tests;

fn canonical_defaults() -> Value {
    serde_json::from_str(include_str!("../../../../config/defaults/base.json")).unwrap()
}

fn patch() -> Value {
    crate::split_system_patch_documents(&canonical_defaults())
        .unwrap()
        .patch
}

fn bundle(media_included: bool, media: Vec<UserDataMediaReference>) -> UserDataBundle {
    new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "desktop-simulator".into(),
            runtime_version: "0.8.1".into(),
        },
        vec![UserDataPreset {
            display_name: "Zed".into(),
            patch: patch(),
        }],
        UserDataMusicalState { patch: patch() },
        UserDataMusicalState { patch: patch() },
        UserPreferenceDelta::empty(),
        media_included,
        media,
        &canonical_defaults(),
    )
    .unwrap()
}

#[test]
fn safe_names_preserve_exact_display_names_and_reject_paths() {
    assert!(is_safe_user_data_name("Soft Kit 01"));
    assert!(!is_safe_user_data_name(" Soft Kit 01"));
    assert!(!is_safe_user_data_name("../escape"));
    assert!(!is_safe_user_data_name("CON"));
    assert!(!is_safe_user_data_name(
        &"x".repeat(USER_DATA_MAX_PRESET_NAME_CHARS + 1)
    ));

    let mut presets = vec![UserDataPreset {
        display_name: "Exact Display Name".into(),
        patch: patch(),
    }];
    let result = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "desktop".into(),
            runtime_version: "test".into(),
        },
        std::mem::take(&mut presets),
        UserDataMusicalState { patch: patch() },
        UserDataMusicalState { patch: patch() },
        UserPreferenceDelta::empty(),
        false,
        Vec::new(),
        &canonical_defaults(),
    )
    .unwrap();
    assert_eq!(result.presets[0].display_name, "Exact Display Name");
}

#[test]
fn optional_media_is_explicit_and_manifested_without_device_paths() {
    let media = media_reference_from_bytes(
        UserDataMediaKind::Sample,
        "kit-kick".into(),
        "Kick.wav".into(),
        b"sample bytes",
    )
    .unwrap();
    let error = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "desktop".into(),
            runtime_version: "test".into(),
        },
        Vec::new(),
        UserDataMusicalState { patch: patch() },
        UserDataMusicalState { patch: patch() },
        UserPreferenceDelta::empty(),
        false,
        vec![media.clone()],
        &canonical_defaults(),
    )
    .unwrap_err();
    assert!(error.contains("mediaIncluded"));

    let result = bundle(true, vec![media]);
    assert!(result.media_included);
    assert!(result
        .manifest
        .iter()
        .any(|entry| entry.path == "media/sample/kit-kick"));
    let bytes = encode_user_data_bundle(&result).unwrap();
    let restored = decode_user_data_bundle(&bytes, &canonical_defaults()).unwrap();
    assert_eq!(restored, result);
}

#[test]
fn media_reference_from_bytes_hashes_and_validates_content() {
    let reference = media_reference_from_bytes(
        UserDataMediaKind::Audio,
        "kick".into(),
        "Kick.wav".into(),
        b"sample bytes",
    )
    .unwrap();
    assert_eq!(reference.size, 12);
    assert_eq!(
        reference.sha256,
        "8e13f6c598de092f99affe5c64d3aca48f4b4e0bea6e396bc257c40482674e3a"
    );

    let error = media_reference_from_bytes(
        UserDataMediaKind::Audio,
        "../escape".into(),
        "Kick.wav".into(),
        b"sample bytes",
    )
    .unwrap_err();
    assert!(error.contains("media id"));
}

#[test]
fn bundle_encoding_is_deterministic_and_hashes_are_stable() {
    let first = bundle(false, Vec::new());
    let mut second = first.clone();
    second.presets.reverse();
    second.manifest = manifest_for_user_data_bundle(&second).unwrap();
    assert_eq!(
        encode_user_data_bundle(&first).unwrap(),
        encode_user_data_bundle(&second).unwrap()
    );
    assert!(first
        .manifest
        .iter()
        .all(|entry| entry.sha256.len() == 64 && entry.sha256.chars().all(|c| !c.is_uppercase())));
}

#[test]
fn a_preset_whose_fx_types_differ_from_the_defaults_exports_and_restores_its_own_params() {
    let stutter = json!({
        "fxType": "stutter",
        "stutter": { "depthPct": 100, "rateHz": 8, "rateMode": 0, "rateNote": 3 },
        "targetKey": "master"
    });
    let reverb =
        json!({ "type": "reverb", "reverb": { "damp": 0.35, "decay": 0.72, "mixPct": 20 } });
    let mut preset = patch();
    preset["runtimeConfig"]["playFx"]["selected"] = stutter.clone();
    preset["runtimeConfig"]["mixer"]["buses"][0]["slot3"] = reverb.clone();
    let exported = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "desktop-simulator".into(),
            runtime_version: "test".into(),
        },
        vec![UserDataPreset {
            display_name: "Stutter".into(),
            patch: preset,
        }],
        UserDataMusicalState { patch: patch() },
        UserDataMusicalState { patch: patch() },
        UserPreferenceDelta::empty(),
        false,
        Vec::new(),
        &canonical_defaults(),
    )
    .unwrap();
    let restored = decode_user_data_bundle(
        &encode_user_data_bundle(&exported).unwrap(),
        &canonical_defaults(),
    )
    .unwrap();
    let runtime = &restored.presets[0].patch["runtimeConfig"];
    assert_eq!(runtime["playFx"]["selected"], stutter);
    assert_eq!(runtime["mixer"]["buses"][0]["slot3"], reverb);
}
