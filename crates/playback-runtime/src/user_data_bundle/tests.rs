use super::*;
use serde_json::{json, Value};

mod archive_reconstruction_tests;
mod canonical_defaults_tests;
mod encoding_tests;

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
fn a_bundle_with_the_most_presets_fits_its_size_limit() {
    let presets = (0..USER_DATA_MAX_PRESETS)
        .map(|index| UserDataPreset {
            display_name: format!("Preset {index}"),
            patch: patch(),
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
        false,
        Vec::new(),
        &canonical_defaults(),
    )
    .unwrap();
    let bytes = encode_user_data_bundle(&bundle).unwrap();
    assert!(bytes.len() < USER_DATA_MAX_BUNDLE_BYTES);
    assert_eq!(
        decode_user_data_bundle(&bytes, &canonical_defaults())
            .unwrap()
            .presets
            .len(),
        USER_DATA_MAX_PRESETS
    );
}

/// The manifest holds the four state entries, every preset and every media reference a bundle
/// may carry.
#[test]
fn a_bundle_with_the_most_presets_and_media_has_room_in_its_manifest() {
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
    assert_eq!(
        bundle.manifest.len(),
        4 + USER_DATA_MAX_PRESETS + USER_DATA_MAX_MEDIA_REFERENCES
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

#[test]
fn preference_delta_is_relative_and_excludes_device_identity_and_paths() {
    let defaults = canonical_defaults();
    let mut current = defaults.clone();
    current["runtimeConfig"]["audioOutputs"] = json!({
        "dac": false,
        "usb": true,
        "hdmi": false
    });
    current["runtimeConfig"]["sound"]["optimizeFor"] = json!("capacity");
    current["runtimeConfig"]["displayBrightness"] = json!(6);
    current["runtimeConfig"]["sampleFavouriteDirs"] = json!(["/private/device/path"]);
    current["runtimeConfig"]["midi"]["outId"] = json!("device-specific-id");

    let delta = preference_delta_from_config(&current, &defaults).unwrap();
    assert_eq!(
        delta.values["audioOutputs"],
        current["runtimeConfig"]["audioOutputs"]
    );
    assert_eq!(delta.values["sound"]["optimizeFor"], "capacity");
    assert_eq!(delta.values["displayBrightness"], 6);
    assert!(!delta.values.contains_key("sampleFavouriteDirs"));
    assert!(!delta.values.contains_key("midi"));

    let applied = apply_user_preference_delta(&defaults, &delta).unwrap();
    assert_eq!(applied["runtimeConfig"]["audioOutputs"]["usb"], true);
    assert_eq!(applied["runtimeConfig"]["sound"]["optimizeFor"], "capacity");
    assert_eq!(applied["runtimeConfig"]["displayBrightness"], 6);
}

#[test]
fn a_bundle_with_preference_changes_decodes_after_encoding() {
    let mut preferences = UserPreferenceDelta::empty();
    preferences
        .values
        .insert("bluetooth".into(), json!({ "enabled": true }));
    preferences
        .values
        .insert("displayBrightness".into(), json!(6));
    let result = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "raspberry-pi-zero-2w".into(),
            runtime_version: "0.8.15".into(),
        },
        Vec::new(),
        UserDataMusicalState { patch: patch() },
        UserDataMusicalState { patch: patch() },
        preferences,
        false,
        Vec::new(),
        &canonical_defaults(),
    )
    .unwrap();
    let bytes = encode_user_data_bundle(&result).unwrap();
    let restored = decode_user_data_bundle(&bytes, &canonical_defaults()).unwrap();
    assert_eq!(restored.preferences, result.preferences);
}

#[test]
fn user_data_rehydration_applies_preferences_before_canonical_portable_patch() {
    let defaults = canonical_defaults();
    let mut preferences = UserPreferenceDelta::empty();
    preferences
        .values
        .insert("displayBrightness".into(), json!(6));
    let mut patch = patch();
    patch["runtimeConfig"]["layers"][0]["name"] = json!("Portable layer");
    patch["runtimeConfig"]["layers"][0]["autoName"] = json!(false);
    patch["runtimeConfig"]["linkLfos"][0] = json!({
        "enabled": true,
        "target": { "key": "instruments.0.mixer.volume", "kind": "number" },
        "period": "1/4",
        "depthPct": 37
    });

    let restored = apply_user_data_patch_and_preferences(&defaults, &patch, &preferences).unwrap();
    assert_eq!(restored["runtimeConfig"]["displayBrightness"], 6);
    assert_eq!(
        restored["runtimeConfig"]["masterVolume"],
        defaults["runtimeConfig"]["masterVolume"]
    );
    assert_eq!(
        restored["runtimeConfig"]["layers"][0]["name"],
        "Portable layer"
    );
    assert_eq!(
        restored["runtimeConfig"]["layers"][1],
        patch["runtimeConfig"]["layers"][1]
    );
    assert_eq!(restored["runtimeConfig"]["linkLfos"][0]["enabled"], true);
    assert_eq!(restored["runtimeConfig"]["linkLfos"][0]["depthPct"], 37);

    patch["runtimeConfig"]["masterVolume"] = json!(1);
    assert_eq!(
        apply_user_data_patch_and_preferences(&defaults, &patch, &preferences).unwrap_err(),
        "a patch can't carry the System setting masterVolume"
    );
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
fn preference_projection_keeps_every_system_scalar() {
    let defaults: Value = crate::desktop_default_config();
    let runtime = defaults["runtimeConfig"].as_object().unwrap();
    let keys = preferences::projection(runtime)
        .into_keys()
        .collect::<Vec<_>>();
    assert_eq!(
        keys,
        [
            "audioOutputs",
            "autoSaveDefault",
            "auxAutoHints",
            "auxAutoMapEnabled",
            "auxManualHints",
            "auxPriority",
            "bluetooth",
            "buttonBrightness",
            "dimTimerSeconds",
            "displayBrightness",
            "ghostTiles",
            "gridBrightness",
            "hdmi",
            "homeVisual",
            "mainFont",
            "masterVolume",
            "midi",
            "numericDisplayMode",
            "perfViewAtBoot",
            "perfViewOnBack",
            "recording",
            "rollingBackups",
            "screenSleepSeconds",
            "smallFont",
            "sound",
            "usb",
        ]
    );
}

/// A backup from before Clock In retired restores its other MIDI preferences without it.
#[test]
fn a_backup_naming_clock_in_restores_its_midi_preferences_without_it() {
    let canonical = canonical_defaults();
    let mut preferences = UserPreferenceDelta::empty();
    preferences.values.insert(
        "midi".into(),
        json!({ "syncMode": "external", "clockInEnabled": true }),
    );
    let applied = apply_user_preference_delta(&canonical, &preferences).unwrap();
    assert_eq!(applied["runtimeConfig"]["midi"]["syncMode"], "external");
    assert!(applied["runtimeConfig"]["midi"]
        .get("clockInEnabled")
        .is_none());
}

/// The synthetic System setting the unit tests' retired-key table lists.
const RETIRED_SETTING: &str = "retiredTestSetting";

/// A backup made before a System setting retired names it in its preferences and may
/// have an Aux turn or a Faders tile on it; it restores without the setting and those targets.
#[test]
fn a_backup_naming_a_retired_system_setting_restores_without_it() {
    let canonical = canonical_defaults();
    let mut preferences = UserPreferenceDelta::empty();
    preferences
        .values
        .insert(RETIRED_SETTING.into(), json!(true));
    preferences
        .values
        .insert("displayBrightness".into(), json!(6));
    let applied = apply_user_preference_delta(&canonical, &preferences).unwrap();
    assert!(applied["runtimeConfig"].get(RETIRED_SETTING).is_none());
    assert_eq!(applied["runtimeConfig"]["displayBrightness"], 6);

    let mut old = normalize_user_data_patch_payload(canonical.clone(), &canonical).unwrap();
    old["runtimeConfig"]["auxBindings"]["aux1"]["turnKey"] = json!(RETIRED_SETTING);
    let tile = old["runtimeConfig"]["faders"]["tiles"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|tile| tile["type"] == "param")
        .unwrap();
    tile["target"] = json!(RETIRED_SETTING);
    let place = (tile["x"].clone(), tile["y"].clone());
    validate_canonical_patch(&old, &canonical, "currentState.patch").unwrap();
    let restored = apply_user_data_patch_and_preferences(&canonical, &old, &preferences).unwrap();
    let system = split_system_patch_documents(&canonical).unwrap().system;
    let composed = compose_system_patch_documents(&system, &old).unwrap();
    for loaded in [&restored, &composed] {
        let runtime = &loaded["runtimeConfig"];
        let aux1 = &runtime["auxBindings"]["aux1"];
        assert!(aux1.is_object(), "{aux1}");
        assert_eq!(aux1["turnKey"], Value::Null);
        assert_eq!(
            aux1["pressAction"],
            canonical["runtimeConfig"]["auxBindings"]["aux1"]["pressAction"]
        );
        let tile = runtime["faders"]["tiles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tile| (tile["x"].clone(), tile["y"].clone()) == place)
            .unwrap();
        assert_eq!(tile["type"], "param");
        assert_eq!(tile["target"], Value::Null);
    }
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
