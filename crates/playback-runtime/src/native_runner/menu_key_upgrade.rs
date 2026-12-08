//! 0.9.0 renamed menu rows that LFO, MIDI CC In, Fader slider, XY and Link slot targets save
//! with their label. Loading a patch saved before then gives each such target its row's new
//! label, only where it still holds the old one.

use super::added_config_keys::for_each_object;
use serde_json::{Map, Value};

const BEHAVIOR_ROW: &str = "layers.*.build.behaviorConfig.*";

/// A renamed target row: its key, where `*` stands for any one key segment, then its old and
/// new label.
const RENAMED_TARGET_LABELS: &[(&str, &str, &str)] = &[
    ("play.fx.target", "Target", "Insert"),
    ("layers.*.link.pitch.scale", "Set", "Scale"),
    ("instruments.*.mixer.panPos", "Pan Pos", "Pan"),
    ("mixer.buses.*.panPos", "Pan Pos", "Pan"),
    (BEHAVIOR_ROW, "Spawn Interval", "Interval"),
    (BEHAVIOR_ROW, "Seed Interval", "Interval"),
    (BEHAVIOR_ROW, "Drop Interval", "Interval"),
    (BEHAVIOR_ROW, "Impulse Interval", "Interval"),
    (BEHAVIOR_ROW, "Spawn Step", "Step"),
    (BEHAVIOR_ROW, "Seed Step", "Step"),
    (BEHAVIOR_ROW, "Spawn Count", "Count"),
];

/// Where a patch saves a target with its label, from `runtimeConfig`.
const LABELED_TARGETS: &[&[&str]] = &[
    &["faders", "sliders", "*", "target"],
    &["faders", "sliders", "*", "shiftTarget"],
    &["linkLfos", "*", "target"],
    &["midiCcMappings", "*", "target"],
    &["xy", "x"],
    &["xy", "y"],
    &["layers", "*", "paramMods", "x", "*"],
    &["layers", "*", "paramMods", "y", "*"],
];

pub(super) fn upgrade_menu_keys(document: &mut Value) {
    let Some(runtime) = document.get_mut("runtimeConfig") else {
        return;
    };
    for path in LABELED_TARGETS {
        for_each_object(runtime, path, &mut relabel_target);
    }
}

fn relabel_target(target: &mut Map<String, Value>) {
    let Some(key) = target.get("key").and_then(Value::as_str) else {
        return;
    };
    let label = target.get("label").and_then(Value::as_str);
    let renamed = RENAMED_TARGET_LABELS
        .iter()
        .find(|(pattern, old, _)| label == Some(*old) && key_matches(pattern, key));
    if let Some((_, _, new)) = renamed {
        target.insert("label".into(), Value::from(*new));
    }
}

fn key_matches(pattern: &str, key: &str) -> bool {
    let mut segments = key.split('.');
    pattern.split('.').all(|step| {
        segments
            .next()
            .is_some_and(|segment| step == "*" || step == segment)
    }) && segments.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::upgrade_menu_keys;
    use serde_json::{json, Value};

    fn target(key: &str, label: &str) -> Value {
        json!({ "key": key, "label": label, "kind": "number", "min": 0, "max": 32, "step": 1 })
    }

    fn patch_with(target: Value) -> Value {
        json!({ "runtimeConfig": {
            "faders": { "sliders": [{ "target": target.clone(), "shiftTarget": target.clone() }] },
            "linkLfos": [{ "target": target.clone() }, { "target": null }],
            "midiCcMappings": [{ "target": target.clone() }],
            "xy": { "x": target.clone(), "y": target.clone() },
            "layers": [{ "paramMods": { "x": [target.clone(), null], "y": [null, target] } }],
        } })
    }

    fn labels(document: &Value) -> Vec<&str> {
        let runtime = &document["runtimeConfig"];
        let slider = &runtime["faders"]["sliders"][0];
        let mods = &runtime["layers"][0]["paramMods"];
        [
            &slider["target"],
            &slider["shiftTarget"],
            &runtime["linkLfos"][0]["target"],
            &runtime["midiCcMappings"][0]["target"],
            &runtime["xy"]["x"],
            &runtime["xy"]["y"],
            &mods["x"][0],
            &mods["y"][1],
        ]
        .into_iter()
        .map(|target| target["label"].as_str().unwrap())
        .collect()
    }

    #[test]
    fn every_labeled_target_on_a_renamed_row_takes_its_new_label_once() {
        for (key, old, new) in [
            ("play.fx.target", "Target", "Insert"),
            ("layers.1.link.pitch.scale", "Set", "Scale"),
            ("instruments.3.mixer.panPos", "Pan Pos", "Pan"),
            ("mixer.buses.2.panPos", "Pan Pos", "Pan"),
            (
                "layers.0.build.behaviorConfig.randomTickInterval",
                "Spawn Interval",
                "Interval",
            ),
            (
                "layers.2.build.behaviorConfig.seedInterval",
                "Seed Interval",
                "Interval",
            ),
            (
                "layers.5.build.behaviorConfig.autoDropInterval",
                "Drop Interval",
                "Interval",
            ),
            (
                "layers.4.build.behaviorConfig.autoImpulseInterval",
                "Impulse Interval",
                "Interval",
            ),
            (
                "layers.0.build.behaviorConfig.spawnStep",
                "Spawn Step",
                "Step",
            ),
            (
                "layers.7.build.behaviorConfig.seedStep",
                "Seed Step",
                "Step",
            ),
            (
                "layers.0.build.behaviorConfig.randomCellsPerTick",
                "Spawn Count",
                "Count",
            ),
            (
                "layers.3.build.behaviorConfig.spawnCount",
                "Spawn Count",
                "Count",
            ),
        ] {
            let mut document = patch_with(target(key, old));
            upgrade_menu_keys(&mut document);
            assert_eq!(labels(&document), vec![new; 8], "{key}");
            let upgraded = document.clone();
            upgrade_menu_keys(&mut document);
            assert_eq!(document, upgraded, "{key}: a second pass changes nothing");
        }
    }

    #[test]
    fn other_rows_and_labels_stay() {
        for (key, label) in [
            ("instruments.0.synth.filter.cutoffHz", "Cutoff"),
            ("layers.1.link.pitch.scale", "Scale"),
            ("layers.1.link.pitch.scaled", "Set"),
            ("play.fx.target.x", "Target"),
            ("mixer.buses.0.slot1.params.mixPct", "Pan Pos"),
            (
                "layers.0.build.behaviorConfig.gliderSpawnInterval",
                "Glider Interval",
            ),
            ("layers.0.build.seed", "Spawn Count"),
        ] {
            let mut document = patch_with(target(key, label));
            let before = document.clone();
            upgrade_menu_keys(&mut document);
            assert_eq!(document, before, "{key}");
        }
    }
}
