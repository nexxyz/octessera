//! The most presets and media a bundle may carry, and what goes past its limits.

use super::*;
use serde_json::json;

/// A bundle with every preset and media reference it may carry fits its size and manifest limits.
#[test]
fn a_bundle_with_the_most_presets_and_media_fits_its_limits() {
    let presets = (0..USER_DATA_MAX_PRESETS)
        .map(|index| UserDataPreset {
            display_name: format!("Preset {index}"),
            patch: patch(),
        })
        .collect();
    let media = (0..USER_DATA_MAX_MEDIA_REFERENCES)
        .map(|index| {
            media_reference_from_bytes(
                UserDataMediaKind::Sample,
                format!("sample-{index}"),
                format!("Sample {index}.wav"),
                index.to_string().as_bytes(),
            )
            .unwrap()
        })
        .collect();
    let bundle = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "desktop".into(),
            runtime_version: "test".into(),
        },
        presets,
        UserDataMusicalState { patch: patch() },
        UserDataMusicalState { patch: patch() },
        UserPreferenceDelta::empty(),
        true,
        media,
        &canonical_defaults(),
    )
    .unwrap();
    let bytes = encode_user_data_bundle(&bundle).unwrap();
    assert!(bytes.len() < USER_DATA_MAX_BUNDLE_BYTES);
    assert_eq!(
        decode_user_data_bundle(&bytes, &canonical_defaults()).unwrap(),
        bundle
    );
}

#[test]
fn limits_and_unknown_fields_are_rejected() {
    let too_many = (0..=USER_DATA_MAX_PRESETS)
        .map(|index| UserDataPreset {
            display_name: format!("Preset {index}"),
            patch: patch(),
        })
        .collect();
    let error = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "desktop".into(),
            runtime_version: "test".into(),
        },
        too_many,
        UserDataMusicalState { patch: patch() },
        UserDataMusicalState { patch: patch() },
        UserPreferenceDelta::empty(),
        false,
        Vec::new(),
        &canonical_defaults(),
    )
    .unwrap_err();
    assert!(error.contains("too many presets"));

    let oversized_media = UserDataMediaReference {
        id: "large".into(),
        kind: UserDataMediaKind::Audio,
        display_name: "large.wav".into(),
        size: USER_DATA_MAX_MEDIA_BYTES + 1,
        sha256: "0".repeat(64),
    };
    let error = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "desktop".into(),
            runtime_version: "test".into(),
        },
        Vec::new(),
        UserDataMusicalState { patch: patch() },
        UserDataMusicalState { patch: patch() },
        UserPreferenceDelta::empty(),
        true,
        vec![oversized_media],
        &canonical_defaults(),
    )
    .unwrap_err();
    assert!(error.contains("media reference"));

    let mut value: Value = serde_json::to_value(bundle(false, Vec::new())).unwrap();
    value["futureField"] = json!(true);
    let error =
        decode_user_data_bundle(&serde_json::to_vec(&value).unwrap(), &canonical_defaults())
            .unwrap_err();
    assert!(error.contains("unknown field") || error.contains("futureField"));

    let mut unknown_preference = bundle(false, Vec::new());
    unknown_preference
        .preferences
        .values
        .insert("futurePreference".into(), json!(true));
    let error = validate_user_data_bundle(&unknown_preference, &canonical_defaults()).unwrap_err();
    assert!(error.contains("futurePreference"));

    let mut unsafe_manifest = serde_json::to_value(bundle(false, Vec::new())).unwrap();
    unsafe_manifest["manifest"][0]["path"] = json!("../escape");
    let error = decode_user_data_bundle(
        &serde_json::to_vec(&unsafe_manifest).unwrap(),
        &canonical_defaults(),
    )
    .unwrap_err();
    assert!(error.contains("unsafe"));
}
