//! A patch saved by 0.8.15 loads on every path with its rows where the menu holds them now and
//! its targets on those rows' keys and labels. The patches are Library presets the boards saved
//! under 0.8.15.

use super::super::{compose_system_patch_documents, with_added_keys};
use super::*;

const STORE_0815_SYSTEM: &str =
    include_str!("../../../tests/fixtures/saved_stores/v0.8.15/system.json");
const STORE_0815_PITCH: &str =
    include_str!("../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Pitch.json");
const STORE_0815_PAN: &str =
    include_str!("../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Pan.json");
const STORE_0815_PATTERN: &str =
    include_str!("../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Pattern.json");
const STORE_0815_INSERT_DRUM: &str =
    include_str!("../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Insert_Drum.json");

/// `runtimeConfig` pointers and the value each loads with.
type Expected = Vec<(&'static str, Value)>;

/// Each patch with what it loads with. MT_Pitch has layer 2 with X off at 3 and Y at -2
/// restarting each section, layer 4 with X at 5 and Y off, a CC on the Enabled switch that goes,
/// and a target on every moved Pitch Steps row. MT_Pan has eight `Pan Pos` targets and an Aux
/// turn and Faders tile on `panPos`, all on the old key.
fn stored_0815_patches() -> Vec<(&'static str, Value, Expected)> {
    let pan_targets = [
        (
            "/faders/sliders/2/target/key",
            json!("instruments.2.mixer.pan"),
        ),
        ("/faders/sliders/2/target/label", json!("Pan")),
        (
            "/faders/sliders/2/shiftTarget/key",
            json!("mixer.buses.0.pan"),
        ),
        ("/faders/sliders/2/shiftTarget/label", json!("Pan")),
        (
            "/layers/0/paramMods/x/0/key",
            json!("instruments.2.mixer.pan"),
        ),
        ("/layers/0/paramMods/x/0/label", json!("Pan")),
        ("/layers/0/paramMods/y/1/key", json!("mixer.buses.3.pan")),
        ("/layers/0/paramMods/y/1/label", json!("Pan")),
        ("/linkLfos/2/target/key", json!("instruments.0.mixer.pan")),
        ("/linkLfos/2/target/label", json!("Pan")),
        ("/midiCcMappings/3/target/key", json!("mixer.buses.2.pan")),
        ("/midiCcMappings/3/target/label", json!("Pan")),
        ("/xy/x/key", json!("mixer.buses.3.pan")),
        ("/xy/x/label", json!("Pan")),
        ("/xy/y/key", json!("instruments.3.mixer.pan")),
        ("/xy/y/label", json!("Pan")),
        ("/instruments/0/mixer/pan", json!(4)),
        ("/instruments/1/mixer/pan", json!(10)),
        ("/instruments/2/mixer/pan", json!(28)),
        ("/instruments/5/mixer/pan", json!(27)),
        ("/mixer/buses/0/pan", json!(0)),
        ("/mixer/buses/1/pan", json!(32)),
        ("/mixer/buses/2/pan", json!(20)),
        ("/mixer/buses/3/pan", json!(12)),
        (
            "/auxBindings/aux3/turnKey",
            json!("instruments.0.mixer.pan"),
        ),
        ("/shiftAuxBindings/aux3/turnKey", json!("mixer.buses.1.pan")),
        ("/faders/tiles/6/target", json!("mixer.buses.1.pan")),
    ];
    let y_steps = json!("layers.1.link.pitch.ySteps");
    vec![
        (
            "MT_Pitch",
            serde_json::from_str(STORE_0815_PITCH).unwrap(),
            vec![
                ("/layers/1/link/pitch/scale", json!("dorian")),
                ("/layers/1/link/pitch/xSteps", json!(0)),
                ("/layers/1/link/pitch/ySteps", json!(-2)),
                ("/layers/1/link/scanMapping", json!("repeat")),
                ("/layers/3/link/pitch/xSteps", json!(5)),
                ("/layers/3/link/pitch/ySteps", json!(0)),
                ("/xy/x/label", json!("Scale")),
                ("/xy/y/key", json!("layers.1.link.scanMapping")),
                ("/xy/y/label", json!("Mapping")),
                ("/xy/y/kind", json!("enum")),
                ("/xy/y/options", json!(["continue", "repeat"])),
                (
                    "/midiCcMappings/0/target/key",
                    json!("layers.3.link.pitch.xSteps"),
                ),
                ("/midiCcMappings/0/target/label", json!("X Steps")),
                ("/midiCcMappings/1/target", Value::Null),
                ("/faders/sliders/0/target/key", y_steps.clone()),
                ("/faders/sliders/0/target/label", json!("Y Steps")),
                (
                    "/faders/tiles/6/target",
                    json!("layers.3.link.pitch.xSteps"),
                ),
                ("/layers/2/paramMods/x/0/key", y_steps.clone()),
                ("/layers/2/paramMods/x/0/label", json!("Y Steps")),
                ("/auxBindings/aux1/turnKey", y_steps),
            ],
        ),
        (
            "MT_Pan",
            serde_json::from_str(STORE_0815_PAN).unwrap(),
            pan_targets.to_vec(),
        ),
        (
            "MT_Pattern",
            serde_json::from_str(STORE_0815_PATTERN).unwrap(),
            vec![
                ("/faders/sliders/1/shiftTarget/label", json!("Interval")),
                ("/layers/3/paramMods/x/0/label", json!("Step")),
                ("/xy/y/label", json!("Interval")),
                ("/layers/4/build/twinkle/pattern", json!(4321)),
                ("/layers/6/build/groove/pattern", json!(77)),
                ("/layers/7/build/clave/pattern", json!(34)),
                ("/layers/7/build/euclid/pattern", json!(12)),
                (
                    "/faders/sliders/1/target/key",
                    json!("layers.4.build.twinkle.pattern"),
                ),
                ("/faders/sliders/1/target/label", json!("Pattern")),
                (
                    "/midiCcMappings/2/target/key",
                    json!("layers.6.build.groove.pattern"),
                ),
                ("/midiCcMappings/2/target/label", json!("Pattern")),
                ("/layers/2/paramMods/y/1/label", json!("Pattern")),
                (
                    "/auxBindings/aux2/turnKey",
                    json!("layers.7.build.clave.pattern"),
                ),
            ],
        ),
        (
            "MT_Insert_Drum",
            serde_json::from_str(STORE_0815_INSERT_DRUM).unwrap(),
            vec![
                ("/instruments/6/midiDrum/gateMs", json!(0)),
                ("/instruments/7/midiDrum/gateMs", json!(2000)),
                ("/midiCcMappings/4/target/label", json!("Insert")),
            ],
        ),
    ]
}

fn assert_loads_with(config: &Value, expected: &[(&str, Value)], path: &str) {
    for (pointer, value) in expected {
        let found = config["runtimeConfig"].pointer(pointer);
        assert_eq!(found, Some(value), "{path}: {pointer}");
    }
}

fn loaded(load: impl FnOnce(&mut NativeRunner)) -> Value {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    load(&mut runner);
    runner.config_payload()
}

#[test]
fn a_0815_patch_loads_its_moved_rows_and_targets_on_every_patch_path() {
    let system: Value = serde_json::from_str(STORE_0815_SYSTEM).unwrap();
    let canonical = NativeRunner::new(NativeRunnerConfig::default())
        .unwrap()
        .config_payload();
    for (name, patch, expected) in stored_0815_patches() {
        let upgraded = with_added_keys(&patch);
        assert_loads_with(&upgraded, &expected, name);
        assert!(!upgraded.to_string().contains("panPos"), "{name}");
        assert_eq!(with_added_keys(&upgraded), upgraded, "{name}: second pass");

        for (path, full) in [
            (
                "stored with System",
                compose_system_patch_documents(&system, &patch),
            ),
            ("booted", compose_system_patch_documents(&system, &patch)),
        ] {
            let composed = loaded(|runner| runner.apply_config_payload(full.unwrap()).unwrap());
            assert_loads_with(&composed, &expected, &format!("{name} {path}"));
        }

        let preset = loaded(|runner| {
            runner
                .apply_patch_payload_preserving_device(patch.clone())
                .unwrap()
        });
        assert_loads_with(&preset, &expected, &format!("{name} preset load"));

        let normalized = normalize_user_data_patch_payload(patch, &canonical).unwrap();
        let imported = loaded(|runner| {
            runner
                .apply_patch_payload_preserving_device(normalized)
                .unwrap()
        });
        assert_loads_with(&imported, &expected, &format!("{name} preset import"));
    }
}

/// The store hands a preset, the Recovery Copy or a dated backup, and the saved default over as
/// they were saved; each loads its old keys on their new rows.
#[test]
fn a_preset_a_saved_copy_and_the_default_load_their_old_keys() {
    for (name, patch, expected) in stored_0815_patches() {
        let payload = Some(patch);
        for result in [
            RuntimeStoreResult::LoadPresetResult {
                name: name.into(),
                payload: payload.clone(),
            },
            RuntimeStoreResult::LoadSavedCopyResult {
                name: "recovery".into(),
                payload: payload.clone(),
            },
            RuntimeStoreResult::LoadDefaultResult {
                payload: payload.clone(),
            },
        ] {
            let context = format!(
                "{name} {}",
                format!("{result:?}").split(' ').next().unwrap()
            );
            let config = loaded(|runner| {
                runner.send(HostMessage::RuntimeResult { result }).unwrap();
            });
            assert_loads_with(&config, &expected, &context);
        }
    }
}

/// Pitch Steps play as before: an axis that was off steps 0, the others step as saved, and Restart
/// Section still restarts the scan's sections.
#[test]
fn a_0815_patch_plays_its_pitch_steps_as_before() {
    use platform_core::AxisStrategy::ScaleStep;
    let patch: Value = serde_json::from_str(STORE_0815_PITCH).unwrap();
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_patch_payload_preserving_device(patch.clone())
        .unwrap();
    for (layer, saved) in patch["runtimeConfig"]["layers"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let steps = |axis: &str| {
            let pitch = &saved["link"][axis]["pitch"];
            if pitch["enabled"] == true {
                pitch["steps"].as_i64().unwrap() as i32
            } else {
                0
            }
        };
        let link = &runner.layers[layer].link;
        let mapping = runner.mapping_config_for_sense(layer, Some(link));
        let profile = runner.interpretation_profile_for_sense(layer, Some(link));
        let (x, y) = (steps("x"), steps("y"));
        assert_eq!(
            (mapping.column_step_degrees, mapping.row_step_degrees),
            (x, y)
        );
        assert_eq!(
            (profile.x, profile.y),
            (ScaleStep { step: x }, ScaleStep { step: y }),
            "L{}",
            layer + 1
        );
    }
    let link = &runner.layers[1].link;
    let restart = runner
        .interpretation_profile_for_sense(1, Some(link))
        .state
        .tick;
    assert!(matches!(
        restart,
        platform_core::TickStrategy::ScanColumnActive {
            repeat_mapping: true,
            ..
        }
    ));
}

/// `patch` as a 0.8.15 export holds it: normalized over the defaults, with its saved targets.
fn exported_by_0815(patch: &Value, expected: &[(&str, Value)], canonical: &Value) -> Value {
    let mut exported = normalize_user_data_patch_payload(patch.clone(), canonical).unwrap();
    for (pointer, _) in expected {
        let target = pointer
            .strip_suffix("/label")
            .or_else(|| pointer.strip_suffix("/key"))
            .unwrap_or(pointer);
        if let Some(saved) = patch["runtimeConfig"].pointer(target) {
            *exported["runtimeConfig"].pointer_mut(target).unwrap() = saved.clone();
        }
    }
    exported
}

/// A 0.8.15 transfer bundle imports its presets and current patch with the moved rows and targets.
#[test]
fn a_0815_transfer_bundle_imports_its_moved_rows_and_targets() {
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
    let (_, pan, pan_expected) = &patches[1];
    let (_, pattern, pattern_expected) = &patches[2];
    bundle.presets[0].patch = exported_by_0815(pan, pan_expected, &canonical);
    bundle.current_state.patch = exported_by_0815(pattern, pattern_expected, &canonical);
    bundle.manifest = manifest_for_user_data_bundle(&bundle).unwrap();
    let bytes = encode_user_data_bundle(&bundle).unwrap();

    let imported = decode_user_data_bundle(&bytes, &canonical).unwrap();
    for (patch, expected) in [
        (&imported.presets[0].patch, pan_expected),
        (&imported.current_state.patch, pattern_expected),
    ] {
        let applied =
            apply_user_data_patch_and_preferences(&canonical, patch, &imported.preferences)
                .unwrap();
        let config = loaded(|runner| runner.apply_config_payload(applied).unwrap());
        assert_loads_with(&config, expected, "transfer bundle");
    }
}
