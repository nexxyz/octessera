//! A patch saved by 0.8.15 loads on every path with its targets on the renamed menu rows labeled
//! as the rows read now. Two of the patches are Library presets the boards saved under 0.8.15.

use super::super::{compose_system_patch_documents, with_added_keys};
use super::*;

const STORE_0815_SYSTEM: &str =
    include_str!("../../../tests/fixtures/saved_stores/v0.8.15/system.json");
const STORE_0815_PATCH: &str =
    include_str!("../../../tests/fixtures/saved_stores/v0.8.15/default.patch.json");
const STORE_0815_PAN: &str =
    include_str!("../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Pan.json");
const STORE_0815_PATTERN: &str =
    include_str!("../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Pattern.json");

/// The `runtimeConfig` pointers of a patch's targets on renamed rows and the label each loads
/// with.
type Labels = Vec<(&'static str, &'static str)>;

/// Each patch with its renamed targets' labels.
fn stored_0815_patches() -> Vec<(&'static str, Value, Labels)> {
    let mut default: Value = serde_json::from_str(STORE_0815_PATCH).unwrap();
    let runtime = &mut default["runtimeConfig"];
    runtime["xy"]["x"] = json!({
        "invert": false, "key": "layers.1.link.pitch.scale", "kind": "enum", "label": "Set",
        "options": platform_core::note_set_ids().collect::<Vec<_>>(),
    });
    runtime["midiCcMappings"][0]["target"] = json!({
        "invert": false, "key": "play.fx.target", "kind": "enum", "label": "Target",
        "options": ["master", "fx_bus_1", "fx_bus_2", "fx_bus_3", "fx_bus_4", "instrument_1",
            "instrument_2", "instrument_3", "instrument_4", "instrument_5", "instrument_6",
            "instrument_7", "instrument_8"],
    });
    vec![
        (
            "default patch",
            default,
            vec![("/xy/x", "Scale"), ("/midiCcMappings/0/target", "Insert")],
        ),
        (
            "MT_Pan",
            serde_json::from_str(STORE_0815_PAN).unwrap(),
            vec![
                ("/faders/sliders/2/target", "Pan"),
                ("/faders/sliders/2/shiftTarget", "Pan"),
                ("/layers/0/paramMods/x/0", "Pan"),
                ("/layers/0/paramMods/y/1", "Pan"),
                ("/linkLfos/2/target", "Pan"),
                ("/midiCcMappings/3/target", "Pan"),
                ("/xy/x", "Pan"),
                ("/xy/y", "Pan"),
            ],
        ),
        (
            "MT_Pattern",
            serde_json::from_str(STORE_0815_PATTERN).unwrap(),
            vec![
                ("/faders/sliders/1/shiftTarget", "Interval"),
                ("/layers/3/paramMods/x/0", "Step"),
                ("/xy/y", "Interval"),
                ("/faders/sliders/1/target", "Seed"),
            ],
        ),
    ]
}

fn assert_labels(config: &Value, labels: &[(&str, &str)], path: &str) {
    for (pointer, label) in labels {
        let target = config["runtimeConfig"].pointer(pointer).unwrap();
        assert_eq!(target["label"], *label, "{path}: {pointer}");
    }
}

fn loaded(load: impl FnOnce(&mut NativeRunner)) -> Value {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    load(&mut runner);
    runner.config_payload()
}

#[test]
fn a_0815_patch_loads_its_targets_with_the_renamed_rows_labels_on_every_patch_path() {
    let system: Value = serde_json::from_str(STORE_0815_SYSTEM).unwrap();
    let canonical = NativeRunner::new(NativeRunnerConfig::default())
        .unwrap()
        .config_payload();
    for (name, patch, labels) in stored_0815_patches() {
        let upgraded = with_added_keys(&patch);
        assert_labels(&upgraded, &labels, name);
        assert_eq!(with_added_keys(&upgraded), upgraded, "{name}: second pass");

        let full = compose_system_patch_documents(&system, &patch).unwrap();
        let composed = loaded(|runner| runner.apply_config_payload(full).unwrap());
        assert_labels(&composed, &labels, &format!("{name} stored with System"));

        let preset = loaded(|runner| {
            runner
                .apply_patch_payload_preserving_device(patch.clone())
                .unwrap()
        });
        assert_labels(&preset, &labels, &format!("{name} preset load"));

        let normalized = normalize_user_data_patch_payload(patch, &canonical).unwrap();
        let imported = loaded(|runner| {
            runner
                .apply_patch_payload_preserving_device(normalized)
                .unwrap()
        });
        assert_labels(&imported, &labels, &format!("{name} preset import"));
    }
}

/// `patch` as a 0.8.15 export holds it: normalized over the defaults, with its saved labels.
fn exported_by_0815(patch: &Value, labels: &[(&str, &str)], canonical: &Value) -> Value {
    let mut exported = normalize_user_data_patch_payload(patch.clone(), canonical).unwrap();
    for (pointer, _) in labels {
        let saved = patch["runtimeConfig"].pointer(pointer).unwrap()["label"].clone();
        exported["runtimeConfig"].pointer_mut(pointer).unwrap()["label"] = saved;
    }
    exported
}

/// A 0.8.15 transfer bundle imports its presets and current patch with the new labels.
#[test]
fn a_0815_transfer_bundle_imports_its_targets_with_the_renamed_rows_labels() {
    use crate::user_data_bundle::{
        apply_user_data_patch_and_preferences, decode_user_data_bundle, encode_user_data_bundle,
        manifest_for_user_data_bundle, new_user_data_bundle, UserDataBundleMetadata,
        UserDataMusicalState, UserDataPreset, UserPreferenceDelta,
    };
    let canonical = NativeRunner::new(NativeRunnerConfig::default())
        .unwrap()
        .config_payload();
    let patch = split_system_patch_documents(&canonical).unwrap().patch;
    let state = || UserDataMusicalState {
        patch: patch.clone(),
    };
    let mut bundle = new_user_data_bundle(
        UserDataBundleMetadata {
            board_profile: "desktop-simulator".into(),
            runtime_version: "0.8.15".into(),
        },
        vec![UserDataPreset {
            display_name: "MT_Pan".into(),
            patch: patch.clone(),
        }],
        state(),
        state(),
        UserPreferenceDelta::empty(),
        false,
        Vec::new(),
        &canonical,
    )
    .unwrap();
    let patches = stored_0815_patches();
    let (_, pan, pan_labels) = &patches[1];
    let (_, pattern, pattern_labels) = &patches[2];
    bundle.presets[0].patch = exported_by_0815(pan, pan_labels, &canonical);
    bundle.current_state.patch = exported_by_0815(pattern, pattern_labels, &canonical);
    bundle.manifest = manifest_for_user_data_bundle(&bundle).unwrap();
    let bytes = encode_user_data_bundle(&bundle).unwrap();

    let imported = decode_user_data_bundle(&bytes, &canonical).unwrap();
    for (patch, labels) in [
        (&imported.presets[0].patch, pan_labels),
        (&imported.current_state.patch, pattern_labels),
    ] {
        let applied =
            apply_user_data_patch_and_preferences(&canonical, patch, &imported.preferences)
                .unwrap();
        let config = loaded(|runner| runner.apply_config_payload(applied).unwrap());
        assert_labels(&config, labels, "transfer bundle");
    }
}
