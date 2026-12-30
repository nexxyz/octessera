//! The System preferences a bundle carries: what the delta keeps, how a restore applies it, and
//! old backups naming settings that are gone.

use super::*;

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

/// A backup from before Clock In and Notes Thru retired restores its other MIDI preferences
/// without them.
#[test]
fn a_backup_naming_clock_in_and_notes_thru_restores_its_midi_preferences_without_them() {
    let canonical = canonical_defaults();
    let mut preferences = UserPreferenceDelta::empty();
    preferences.values.insert(
        "midi".into(),
        json!({ "syncMode": "external", "clockInEnabled": true, "notesThru": true }),
    );
    let applied = apply_user_preference_delta(&canonical, &preferences).unwrap();
    assert_eq!(applied["runtimeConfig"]["midi"]["syncMode"], "external");
    for retired in ["clockInEnabled", "notesThru"] {
        assert!(applied["runtimeConfig"]["midi"].get(retired).is_none());
    }
}

#[test]
fn a_backup_with_cpu_guard_at_the_old_12_or_16_voices_restores_at_32() {
    let canonical = canonical_defaults();
    for old_mode in ["fixed12", "fixed16"] {
        let mut preferences = UserPreferenceDelta::empty();
        preferences
            .values
            .insert("sound".into(), json!({ "voiceStealingMode": old_mode }));
        let applied = apply_user_preference_delta(&canonical, &preferences).unwrap();
        assert_eq!(
            applied["runtimeConfig"]["sound"]["voiceStealingMode"],
            "fixed32"
        );
    }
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
