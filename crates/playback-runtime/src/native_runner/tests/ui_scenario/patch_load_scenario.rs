//! Every patch load (Library preset, Factory Patch, default patch) replaces the patch whole and
//! leaves the System alone: nothing of the live patch survives at an index, key or binding
//! field the loaded patch leaves out.
use super::device_driver::DeviceDriver;
use super::visible_menu_driver::VisibleMenuDriver;
use crate::native_runner::{
    portable_patch_projection, split_system_patch_documents, with_added_keys, without_retired_keys,
};
use crate::protocol::{RuntimePlatformEffect, RuntimeStoreResult};
use serde_json::{json, Value};

const LOOPER: usize = 2;
pub(super) const SCENARIO_PATCH: &str =
    include_str!("../../../../../../apps/desktop/src-tauri/tests/e2e/fixtures/scenario_patch.json");
pub(super) const RELEASED_PRESETS: [(&str, &str); 5] = [
    (
        "MT_Insert_Drum",
        include_str!("../../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Insert_Drum.json"),
    ),
    (
        "MT_Pan",
        include_str!("../../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Pan.json"),
    ),
    (
        "MT_Pattern",
        include_str!("../../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Pattern.json"),
    ),
    (
        "MT_Pitch",
        include_str!("../../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Pitch.json"),
    ),
    (
        "MT_Stamps",
        include_str!("../../../../tests/fixtures/saved_stores/v0.8.15/patches/MT_Stamps.json"),
    ),
];

pub(super) fn factory_patch(device: &mut DeviceDriver) {
    let mut menu = VisibleMenuDriver::new(device);
    menu.back_to_root();
    menu.open_group("System");
    menu.open_group("Maintenance");
    menu.open_group_exact("Reset");
    menu.activate_action("Factory Patch");
    menu.confirm("Confirm Factory");
    menu.settle_deferred_work();
    assert_eq!(device.snapshot()["display"]["toast"], "Factory loaded");
}

pub(super) fn factory_device() -> DeviceDriver {
    let mut device = DeviceDriver::new();
    factory_patch(&mut device);
    device
}

/// Loads `preset` from the Library as the store answers a Load, and checks it was accepted.
fn load_preset(device: &mut DeviceDriver, preset: Value) -> Value {
    device.send_store_result(RuntimeStoreResult::LoadPresetResult {
        name: "Edited".into(),
        payload: Some(preset),
    });
    let toast = device.snapshot()["display"]["toast"].as_str().unwrap_or("");
    assert_eq!(toast, "Loaded Edited");
    device.config_payload()["runtimeConfig"].clone()
}

#[test]
fn a_preset_with_another_play_fx_than_the_live_one_loads_its_own_params() {
    let mut device = factory_device();
    assert_eq!(
        device.config_payload()["runtimeConfig"]["playFx"]["selected"]["fxType"],
        "freeze"
    );
    let stutter = json!({
        "fxType": "stutter",
        "params": { "depthPct": 100, "rateHz": 8 },
        "targetKey": "master"
    });
    let mut preset = device.patch_payload();
    preset["runtimeConfig"]["playFx"]["selected"] = stutter.clone();
    assert_eq!(
        load_preset(&mut device, preset)["playFx"]["selected"],
        stutter
    );
}

#[test]
fn a_preset_with_another_bus_effect_than_the_live_one_loads_its_own_params() {
    let mut device = factory_device();
    assert_eq!(
        device.config_payload()["runtimeConfig"]["mixer"]["buses"][0]["slot3"]["type"],
        "duck"
    );
    let reverb =
        json!({ "type": "reverb", "params": { "damp": 0.35, "decay": 0.72, "mixPct": 20 } });
    let mut preset = device.patch_payload();
    preset["runtimeConfig"]["mixer"]["buses"][0]["slot3"] = reverb.clone();
    assert_eq!(
        load_preset(&mut device, preset)["mixer"]["buses"][0]["slot3"],
        reverb
    );
}

#[test]
fn factory_patch_loads_after_the_play_fx_type_changed() {
    let mut device = factory_device();
    let mut menu = VisibleMenuDriver::new(&mut device);
    menu.back_to_root();
    menu.open_group("Play");
    menu.open_group("FX");
    menu.edit_enum_to("FX Type", "stutter");
    assert_eq!(
        device.config_payload()["runtimeConfig"]["playFx"]["selected"]["fxType"],
        "stutter"
    );
    factory_patch(&mut device);
    assert_eq!(
        device.config_payload()["runtimeConfig"]["playFx"]["selected"]["fxType"],
        "freeze"
    );
}

#[test]
fn factory_patch_replaces_a_looper_recording_with_the_factory_one() {
    let mut device = factory_device();
    let factory_state =
        device.config_payload()["runtimeConfig"]["layers"][LOOPER]["build"]["savedState"].clone();
    assert_eq!(factory_state["steps"][0], json!([]));
    let mut recorded = device.config_payload();
    recorded["runtimeConfig"]["layers"][LOOPER]["build"]["savedState"]["steps"][0] =
        json!([{ "kind": "press", "tile": 5 }, { "kind": "release", "tile": 5 }]);
    device.apply_config_payload(recorded);
    factory_patch(&mut device);
    assert_eq!(
        device.config_payload()["runtimeConfig"]["layers"][LOOPER]["build"]["savedState"],
        factory_state
    );
}

#[test]
fn a_preset_with_fewer_play_fx_stamps_loads_only_its_own() {
    let mut device = factory_device();
    let mut preset = device.patch_payload();
    let stamps = preset["runtimeConfig"]["playFx"]["assignments"]
        .as_array_mut()
        .unwrap();
    assert!(stamps.len() > 2);
    stamps.truncate(2);
    let kept = stamps.clone();
    assert_eq!(
        load_preset(&mut device, preset)["playFx"]["assignments"],
        Value::Array(kept)
    );
}

#[test]
fn a_preset_with_fewer_fader_tiles_loads_only_its_own() {
    let mut device = factory_device();
    let mut preset = device.patch_payload();
    let tiles = preset["runtimeConfig"]["faders"]["tiles"]
        .as_array_mut()
        .unwrap();
    assert!(tiles.len() > 1);
    assert_eq!(tiles[0]["type"], "action");
    let own = json!([{
        "x": tiles[0]["x"],
        "y": tiles[0]["y"],
        "type": "param",
        "action": null,
        "shiftAction": null,
        "target": "layers.4.build.behaviorConfig.density"
    }]);
    preset["runtimeConfig"]["faders"]["tiles"] = own.clone();
    assert_eq!(load_preset(&mut device, preset)["faders"]["tiles"], own);
}

#[test]
fn a_preset_binding_keeps_none_of_the_live_bindings_fields() {
    let mut device = factory_device();
    let mut live = device.patch_payload();
    live["runtimeConfig"]["faders"]["sliders"][1]["target"] = json!({
        "key": "layers.2.algorithmStep",
        "label": "Step Rate",
        "kind": "enum",
        "options": ["1/32T", "1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4"],
        "invert": false
    });
    load_preset(&mut device, live);
    let live = device.config_payload()["runtimeConfig"]["faders"]["sliders"].clone();
    assert_eq!(live[0]["target"]["userMin"], 109);

    let mut preset = device.patch_payload();
    let unranged = json!({
        "invert": false,
        "key": "instruments.3.fm.index",
        "kind": "number",
        "max": 100,
        "min": 0,
        "step": 1
    });
    let fewer_options = json!({
        "invert": false,
        "key": "layers.2.algorithmStep",
        "kind": "enum",
        "options": ["1/16", "1/8"]
    });
    preset["runtimeConfig"]["faders"]["sliders"][0]["target"] = unranged.clone();
    preset["runtimeConfig"]["faders"]["sliders"][1]["target"] = fewer_options.clone();
    let sliders = &load_preset(&mut device, preset)["faders"]["sliders"];
    assert_eq!(sliders[0]["target"], unranged);
    assert_eq!(sliders[1]["target"], fewer_options);
}

/// A 0.8.15 export merged factory ranges into retargeted bindings; one outside the target loads full.
#[test]
fn a_preset_binding_range_outside_its_target_range_loads_as_the_full_range() {
    let mut device = factory_device();
    let mut preset = device.patch_payload();
    preset["runtimeConfig"]["faders"]["sliders"][0]["target"] = json!({
        "key": "mixer.buses.0.pan",
        "label": "Pan",
        "kind": "number",
        "min": 0,
        "max": 32,
        "step": 1,
        "userMin": 109,
        "userMax": 207,
        "invert": false
    });
    let target = &load_preset(&mut device, preset)["faders"]["sliders"][0]["target"];
    assert_eq!(target["key"], "mixer.buses.0.pan");
    assert_eq!(target.get("userMin"), None);
    assert_eq!(target.get("userMax"), None);
}

/// The patch a load of `file` must leave: the file itself in the current schema, its pattern
/// layers showing their grid at Play.
pub(super) fn upgraded(file: &Value) -> Value {
    let patch = portable_patch_projection(&with_added_keys(&without_retired_keys(file))).unwrap();
    with_pattern_play_grids(patch)
}

/// `patch` as a load leaves it: the load rewinds the transport, so each pattern layer shows the
/// grid its saved settings draw at Play, not the grid it was saved with.
fn with_pattern_play_grids(mut patch: Value) -> Value {
    let layers = patch["runtimeConfig"]["layers"].as_array_mut();
    for build in layers
        .into_iter()
        .flatten()
        .map(|layer| &mut layer["build"])
    {
        let behavior = build["behaviorId"]
            .as_str()
            .and_then(platform_core::get_native_behavior);
        let Some(behavior) = behavior.filter(|behavior| behavior.is_pattern()) else {
            continue;
        };
        let Some(state) = build["savedState"].as_object_mut() else {
            continue;
        };
        let mut settings = state.clone();
        settings.remove("tiles");
        let drawn = behavior.init(Value::Object(settings)).unwrap();
        state.insert(
            "tiles".into(),
            behavior.serialize(&drawn).unwrap()["tiles"].clone(),
        );
    }
    patch
}

pub(super) fn system_document(device: &DeviceDriver) -> Value {
    split_system_patch_documents(&device.config_payload())
        .unwrap()
        .system
}

fn system_bytes(device: &DeviceDriver) -> Vec<u8> {
    serde_json::to_vec(&system_document(device)).unwrap()
}

/// A board with its audio rows, every System setting it shows turned away from its default
/// through the menu.
fn board_with_edited_system() -> DeviceDriver {
    let mut device = DeviceDriver::with_config(crate::NativeRunnerConfig {
        jack_audio_required: true,
        audio_optimization_capacity_available: true,
        ..crate::NativeRunnerConfig::default()
    });
    factory_patch(&mut device);
    let before = system_document(&device);
    let mut menu = VisibleMenuDriver::new(&mut device);
    menu.back_to_root();
    menu.open_group("System");
    menu.open_group("Display");
    menu.edit_number_by("OLED Bright", -3);
    menu.back();
    menu.open_group("Audio");
    menu.edit_number_by("Master Vol", -10);
    menu.edit_bool_to("HDMI Audio", "on");
    menu.edit_enum_to("Perf. Mode", "Cap");
    menu.settle_deferred_work();
    let after = system_document(&device);
    let runtime = &after["runtimeConfig"];
    for (key, value) in [
        ("displayBrightness", &runtime["displayBrightness"]),
        ("masterVolume", &runtime["masterVolume"]),
        ("audioOutputs", &runtime["audioOutputs"]),
        ("sound", &runtime["sound"]),
    ] {
        assert_ne!(*value, before["runtimeConfig"][key], "{key} did not change");
    }
    device
}

pub(super) enum Load {
    Preset,
    Default,
    Factory,
    Empty,
    Restore,
    Bundle,
}

/// How many MIDI panics `effects` holds.
pub(super) fn panics(effects: &[RuntimePlatformEffect]) -> usize {
    effects
        .iter()
        .filter(|effect| matches!(effect, RuntimePlatformEffect::MidiPanic))
        .count()
}

pub(super) fn empty_patch(device: &mut DeviceDriver) {
    let mut menu = VisibleMenuDriver::new(device);
    menu.back_to_root();
    menu.open_group("System");
    menu.open_group("Maintenance");
    menu.open_group_exact("Reset");
    menu.activate_action("Empty Patch");
    menu.confirm("Confirm Load Empty");
    menu.settle_deferred_work();
    assert_eq!(device.snapshot()["display"]["toast"], "Empty patch");
}

/// Loads deliberately different patches over each other through every load on a board whose
/// System is edited away from its defaults: each leaves exactly its file, upgraded, and the System
/// byte for byte as it was; a Restore brings back its patch the same way and adds only its saved
/// System preferences.
#[test]
fn every_load_leaves_exactly_the_loaded_patch_and_the_same_system() {
    let factory = upgraded(&crate::native_runner::factory_patch_document().unwrap());
    let empty = upgraded(&crate::native_runner::clear_patch_state::empty_patch_document().unwrap());
    let scenario =
        crate::split_system_patch_documents(&serde_json::from_str(SCENARIO_PATCH).unwrap())
            .unwrap()
            .patch;
    let presets = RELEASED_PRESETS
        .iter()
        .map(|(name, file)| (*name, serde_json::from_str::<Value>(file).unwrap()))
        .collect::<Vec<_>>();
    let mut device = board_with_edited_system();
    let mut system = system_bytes(&device);
    let mut steps = vec![("empty", empty.clone(), Load::Empty)];
    for (index, (name, preset)) in presets.iter().enumerate() {
        steps.push((name, preset.clone(), Load::Preset));
        steps.push(("e2e scenario", scenario.clone(), Load::Default));
        steps.push(("empty", empty.clone(), Load::Empty));
        let next = &presets[(index + 2) % presets.len()];
        steps.push((next.0, next.1.clone(), Load::Default));
        steps.push(("factory", factory.clone(), Load::Factory));
        steps.push(("e2e scenario", scenario.clone(), Load::Preset));
    }
    for (step, (name, file, load)) in steps.into_iter().enumerate() {
        match load {
            Load::Preset => {
                device.send_store_result(RuntimeStoreResult::LoadPresetResult {
                    name: "P".into(),
                    payload: Some(file.clone()),
                });
                assert_eq!(device.snapshot()["display"]["toast"], "Loaded P", "{name}");
            }
            Load::Default => {
                device.send_store_result(RuntimeStoreResult::LoadDefaultResult {
                    payload: Some(file.clone()),
                });
                assert_eq!(
                    device.snapshot()["display"]["toast"],
                    "Patch loaded",
                    "{name}"
                );
            }
            Load::Factory => factory_patch(&mut device),
            Load::Empty => empty_patch(&mut device),
            Load::Restore | Load::Bundle => unreachable!("restores run between the steps"),
        }
        assert_eq!(device.patch_payload(), upgraded(&file), "{name}");
        assert_eq!(system_bytes(&device), system, "{name}: System");

        if step % 6 == 3 {
            let (restored_name, restored_file) = &presets[(step / 6 + 1) % presets.len()];
            assert_ne!(device.patch_payload(), upgraded(restored_file));
            let mut restored_system = system_document(&device);
            restored_system["runtimeConfig"]["displayBrightness"] = json!(3 + step % 5);
            let host = device.restore(restored_system.clone(), restored_file.clone());
            assert_eq!(device.snapshot()["display"]["title"], "Restore complete");
            assert_eq!(
                device.patch_payload(),
                upgraded(restored_file),
                "{restored_name}: Restore"
            );
            assert_eq!(
                system_document(&device),
                restored_system,
                "{name}: Restore changes the System only by its restored preference"
            );
            assert_eq!(panics(&host.effects), 1);
            device.press_main();
            assert_ne!(device.snapshot()["display"]["title"], "Restore complete");
            system = system_bytes(&device);
        }
    }
}

/// Every patch Octessera ships or has saved composes with a released System, so it holds every
/// key a fresh patch holds: a key added without its upgrade step in `added_config_keys` fails
/// here before it fails a load.
#[test]
fn every_kept_patch_holds_every_key_of_a_fresh_patch() {
    let system: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/saved_stores/v0.8.15/system.json"
    ))
    .unwrap();
    let released_default: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/saved_stores/v0.8.15/default.patch.json"
    ))
    .unwrap();
    let scenario =
        crate::split_system_patch_documents(&serde_json::from_str(SCENARIO_PATCH).unwrap())
            .unwrap()
            .patch;
    let mut documents = vec![
        ("0.8.15 default patch", released_default),
        (
            "factory patch",
            crate::native_runner::factory_patch_document().unwrap(),
        ),
        (
            "empty patch",
            crate::native_runner::clear_patch_state::empty_patch_document().unwrap(),
        ),
        ("e2e scenario patch", scenario),
    ];
    documents.extend(
        RELEASED_PRESETS
            .iter()
            .map(|(name, file)| (*name, serde_json::from_str(file).unwrap())),
    );
    for (name, document) in documents {
        crate::compose_system_patch_documents(&system, &document)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
    }
    let mut missing: Value = serde_json::from_str(RELEASED_PRESETS[0].1).unwrap();
    missing["runtimeConfig"]["layers"][2]["link"]
        .as_object_mut()
        .unwrap()
        .remove("scanMode");
    assert_eq!(
        crate::compose_system_patch_documents(&system, &missing).unwrap_err(),
        "the patch leaves out runtimeConfig.layers[2].link.scanMode"
    );
    let factory = crate::native_runner::factory_patch_document().unwrap();
    let mut stamp_without_slot = factory;
    stamp_without_slot["runtimeConfig"]["instruments"][1]["sample"]["assignments"][0]
        .as_object_mut()
        .unwrap()
        .remove("sampleSlot");
    assert_eq!(
        crate::compose_system_patch_documents(&system, &stamp_without_slot).unwrap_err(),
        "the patch leaves out runtimeConfig.instruments[1].sample.assignments[0].sampleSlot"
    );
    let mut device = factory_device();
    device.send_store_result(RuntimeStoreResult::LoadPresetResult {
        name: "P".into(),
        payload: Some(missing),
    });
    assert_eq!(device.snapshot()["display"]["title"], "CAN'T LOAD");
    let mut runner = crate::NativeRunner::new(crate::NativeRunnerConfig::default()).unwrap();
    let before = runner.config_payload();
    let mut missing = runner.patch_payload().unwrap();
    missing["runtimeConfig"]["layers"][2]["link"]
        .as_object_mut()
        .unwrap()
        .remove("scanMode");
    assert_eq!(
        runner
            .apply_patch_payload_preserving_device(missing)
            .unwrap_err(),
        "the patch leaves out runtimeConfig.layers[2].link.scanMode"
    );
    assert_eq!(runner.config_payload(), before);
}
