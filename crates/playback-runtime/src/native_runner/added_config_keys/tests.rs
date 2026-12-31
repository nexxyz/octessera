use super::super::{compose_system_patch_documents, split_system_patch_documents};
use super::{added_keys, with_added_keys};
use crate::native_runner::link_payload::wheel_payload;
use crate::native_runner::state_link::{bending_wheel_lanes, wheel_lanes};
use serde_json::{json, Value};

/// The value at `path`, reading a `*` step at the first array item that has the rest.
fn value_at<'a>(document: &'a Value, path: &[&str]) -> Option<&'a Value> {
    fn step<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
        match path.split_first() {
            None => Some(value),
            Some((&"*", rest)) => value.as_array()?.iter().find_map(|item| step(item, rest)),
            Some((key, rest)) => step(value.get(*key)?, rest),
        }
    }
    step(&document["runtimeConfig"], path)
}

#[test]
fn every_added_key_defaults_to_the_shipped_value() {
    for full in [crate::pi_default_config(), crate::desktop_default_config()] {
        let mut runner = super::super::NativeRunner::new(Default::default()).unwrap();
        runner.apply_config_payload(full.clone()).unwrap();
        let saved = runner.config_payload();
        for key in added_keys() {
            let shipped = value_at(&full, key.path).or_else(|| value_at(&saved, key.path));
            assert_eq!(shipped, Some(&(key.default)()), "{:?}", key.path);
        }
    }
}

#[test]
fn a_document_saved_before_an_added_key_loads_with_its_default() {
    let full: Value = crate::pi_default_config();
    let documents = split_system_patch_documents(&full).unwrap();
    let mut old_system = documents.system.clone();
    old_system["runtimeConfig"]["midi"]
        .as_object_mut()
        .unwrap()
        .remove("notesIn");
    let mut old_patch = documents.patch.clone();
    for layer in old_patch["runtimeConfig"]["layers"].as_array_mut().unwrap() {
        layer["link"].as_object_mut().unwrap().remove("scanLanes");
    }

    let composed = compose_system_patch_documents(&old_system, &old_patch)
        .expect("documents saved before the added keys load");
    assert_eq!(
        composed,
        compose_system_patch_documents(&documents.system, &documents.patch).unwrap()
    );
}

#[test]
fn an_added_key_keeps_a_saved_value_and_stays_in_its_own_document() {
    let system = json!({
        "kind": "octessera.system",
        "runtimeConfig": { "midi": { "notesIn": false }, "layers": [{ "link": {} }] }
    });
    assert_eq!(with_added_keys(&system), system);
    let stamped = json!({ "delayStamps": [], "delayStampTiles": [] });
    let patch = json!({
        "kind": "octessera.patch",
        "runtimeConfig": { "midi": {}, "layers": [{ "link": stamped }, { "link": stamped }] }
    });
    let link = json!({
        "delayStamps": [], "delayStampTiles": [], "scanMapping": "continue",
        "scanLanes": "poly",
        "alwaysNoteOff": true,
        "intensity": super::super::link_payload::intensity_payload(&Default::default()),
        "pitchWheel": wheel_payload(&bending_wheel_lanes()),
        "modWheel": wheel_payload(&wheel_lanes()),
        "pressure": wheel_payload(&wheel_lanes())
    });
    assert_eq!(
        with_added_keys(&patch),
        json!({
            "kind": "octessera.patch",
            "runtimeConfig": {
                "midi": {},
                "launchAt": "bar",
                "layers": [{ "link": link }, { "link": link }]
            }
        })
    );
}

/// A parked kit saves and loads back at its Base Vel, the new-kit 96 as well as another, also when
/// another of its settings is changed.
#[test]
fn a_parked_kit_loads_back_at_its_base_vel() {
    for (base_vel, follow_pitch) in [(96, false), (96, true), (127, false), (127, true)] {
        let mut runner = super::super::NativeRunner::new(Default::default()).unwrap();
        let mut payload = runner.config_payload();
        payload["runtimeConfig"]["instruments"][1]["type"] = json!("synth");
        payload["runtimeConfig"]["instruments"][1]["drum"]["baseVelocity"] = json!(base_vel);
        payload["runtimeConfig"]["instruments"][1]["drum"]["followPitch"] = json!(follow_pitch);
        runner.apply_config_payload(payload).unwrap();
        let documents = split_system_patch_documents(&runner.config_payload()).unwrap();
        let composed = compose_system_patch_documents(&documents.system, &documents.patch).unwrap();
        assert_eq!(
            composed["runtimeConfig"]["instruments"][1]["drum"]["baseVelocity"],
            json!(base_vel)
        );
    }
}
