use super::upgrade_menu_keys;
use serde_json::{json, Value};

fn target(key: &str, label: &str) -> Value {
    json!({ "key": key, "label": label, "kind": "number", "min": 0, "max": 32, "step": 1 })
}

fn patch_with(target: Value) -> Value {
    let key = target["key"].clone();
    json!({ "runtimeConfig": {
        "auxBindings": { "aux1": { "turnKey": key.clone(), "pressAction": null } },
        "shiftAuxBindings": { "aux2": { "turnKey": key.clone(), "pressAction": null } },
        "faders": {
            "sliders": [{ "target": target.clone(), "shiftTarget": target.clone() }],
            "tiles": [{ "type": "param", "target": key, "x": 7, "y": 0 }],
        },
        "linkLfos": [{ "target": target.clone() }, { "target": null }],
        "midiCcMappings": [{ "target": target.clone() }],
        "xy": { "x": target.clone(), "y": target.clone() },
        "layers": [{ "paramMods": { "x": [target.clone(), null], "y": [null, target] } }],
    } })
}

/// Every target a patch saves with its label.
fn labeled_targets(document: &Value) -> Vec<&Value> {
    let runtime = &document["runtimeConfig"];
    let slider = &runtime["faders"]["sliders"][0];
    let mods = &runtime["layers"][0]["paramMods"];
    vec![
        &slider["target"],
        &slider["shiftTarget"],
        &runtime["linkLfos"][0]["target"],
        &runtime["midiCcMappings"][0]["target"],
        &runtime["xy"]["x"],
        &runtime["xy"]["y"],
        &mods["x"][0],
        &mods["y"][1],
    ]
}

/// Every target a patch saves as a key alone: the Aux turns and the Faders tile.
fn key_targets(document: &Value) -> Vec<&Value> {
    let runtime = &document["runtimeConfig"];
    vec![
        &runtime["auxBindings"]["aux1"]["turnKey"],
        &runtime["shiftAuxBindings"]["aux2"]["turnKey"],
        &runtime["faders"]["tiles"][0]["target"],
    ]
}

fn labels(document: &Value) -> Vec<&str> {
    labeled_targets(document)
        .into_iter()
        .map(|target| target["label"].as_str().unwrap())
        .collect()
}

fn upgraded_once(mut document: Value, case: &str) -> Value {
    upgrade_menu_keys(&mut document);
    let upgraded = document.clone();
    upgrade_menu_keys(&mut document);
    assert_eq!(document, upgraded, "{case}: a second pass changes nothing");
    document
}

#[test]
fn every_labeled_target_on_a_renamed_row_takes_its_new_label_once() {
    for (key, old, new) in [
        ("play.fx.target", "Target", "Insert"),
        ("layers.1.link.pitch.scale", "Set", "Scale"),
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

#[test]
fn every_target_on_a_moved_row_takes_its_new_key_and_label_once() {
    for (old_key, new_key, old, new) in [
        (
            "layers.1.link.x.pitch.steps",
            "layers.1.link.pitch.xSteps",
            "Steps",
            "X Steps",
        ),
        (
            "layers.3.link.y.pitch.steps",
            "layers.3.link.pitch.ySteps",
            "Steps",
            "Y Steps",
        ),
        (
            "layers.0.link.x.pitch.restartEachSection",
            "layers.0.link.scanMapping",
            "Restart Section",
            "Mapping",
        ),
        (
            "layers.0.link.pitch.xRestartEachSection",
            "layers.0.link.scanMapping",
            "X Restart",
            "Mapping",
        ),
        (
            "layers.7.link.y.pitch.restartEachSection",
            "layers.7.link.scanMapping",
            "Restart Section",
            "Mapping",
        ),
        (
            "layers.7.link.pitch.yRestartEachSection",
            "layers.7.link.scanMapping",
            "Y Restart",
            "Mapping",
        ),
        (
            "layers.4.build.behaviorConfig.seed",
            "layers.4.build.behaviorConfig.pattern",
            "Seed",
            "Pattern",
        ),
        (
            "instruments.3.mixer.panPos",
            "instruments.3.mixer.pan",
            "Pan Pos",
            "Pan",
        ),
        (
            "mixer.buses.2.panPos",
            "mixer.buses.2.pan",
            "Pan Pos",
            "Pan",
        ),
    ] {
        let document = upgraded_once(patch_with(target(old_key, old)), old_key);
        for target in labeled_targets(&document) {
            assert_eq!(
                (&target["key"], &target["label"]),
                (&json!(new_key), &json!(new))
            );
        }
        for key in key_targets(&document) {
            assert_eq!(key, new_key, "{old_key}");
        }
    }
}

#[test]
fn a_moved_target_keeps_a_label_that_is_not_the_old_one() {
    let document = upgraded_once(
        patch_with(target("layers.1.link.y.pitch.steps", "Y Pitch")),
        "custom label",
    );
    for target in labeled_targets(&document) {
        assert_eq!(target["key"], "layers.1.link.pitch.ySteps");
        assert_eq!(target["label"], "Y Pitch");
    }
}

#[test]
fn every_target_on_a_retired_link_row_loads_with_none() {
    for (key, label) in [
        ("layers.1.link.x.pitch.enabled", "Enabled"),
        ("layers.2.link.y.pitch.enabled", "Enabled"),
        ("layers.3.link.triggerProbabilityNoteOffs", "Prob Note Off"),
        ("sound.velocityScalePct", "Vel Scale"),
        ("sound.velocityCurve", "Vel Curve"),
    ] {
        let document = upgraded_once(patch_with(target(key, label)), key);
        for target in labeled_targets(&document)
            .into_iter()
            .chain(key_targets(&document))
        {
            assert!(target.is_null(), "{key}: {target}");
        }
    }
}

fn old_axis(enabled: bool, steps: i32, restart: bool) -> Value {
    json!({
        "pitch": { "enabled": enabled, "steps": steps, "restartEachSection": restart },
        "velocity": { "enabled": false },
    })
}

#[test]
fn pitch_steps_move_into_note_mapping_with_an_axis_that_was_off_at_0() {
    let document = upgraded_once(
        json!({ "runtimeConfig": { "layers": [{ "link": {
            "pitch": { "scale": "dorian" },
            "x": old_axis(false, 3, false),
            "y": old_axis(true, -2, true),
        } }] } }),
        "pitch steps",
    );
    assert_eq!(
        document["runtimeConfig"]["layers"][0]["link"],
        json!({
            "pitch": {
                "scale": "dorian",
                "xSteps": 0,
                "ySteps": -2,
            },
            "scanMapping": "repeat",
            "x": { "velocity": { "enabled": false } },
            "y": { "velocity": { "enabled": false } },
        })
    );
}

/// One Mapping takes the restart of the axis the saved Scan Axis split, whatever the other said.
#[test]
fn the_restart_of_the_saved_scan_axis_becomes_the_mapping() {
    for (axis, x, y, mapping) in [
        ("columns", false, true, "repeat"),
        ("columns", true, false, "continue"),
        ("rows", true, false, "repeat"),
        ("rows", false, true, "continue"),
    ] {
        let document = upgraded_once(
            json!({ "runtimeConfig": { "layers": [{ "link": {
                "scanAxis": axis,
                "pitch": { "xRestartEachSection": x, "yRestartEachSection": y },
            } }] } }),
            "section restarts",
        );
        assert_eq!(
            document["runtimeConfig"]["layers"][0]["link"],
            json!({ "scanAxis": axis, "pitch": {}, "scanMapping": mapping })
        );
    }
}

/// A patch with both restarts bound loads the target of the axis the saved Scan Axis split.
#[test]
fn a_bound_restart_of_the_other_axis_goes() {
    for (axis, bound) in [("rows", ["Mapping", ""]), ("columns", ["", "Mapping"])] {
        let document = upgraded_once(
            json!({ "runtimeConfig": {
                "layers": [{ "link": { "scanAxis": axis, "pitch": {} } }],
                "xy": {
                    "x": target("layers.0.link.pitch.xRestartEachSection", "X Restart"),
                    "y": target("layers.0.link.pitch.yRestartEachSection", "Y Restart"),
                },
            } }),
            "both restarts",
        );
        let xy = &document["runtimeConfig"]["xy"];
        let labels = [&xy["x"], &xy["y"]].map(|target| target["label"].as_str().unwrap_or(""));
        assert_eq!(labels, bound, "{axis}");
    }
}

/// A switch bound before turns the Mapping as a choice.
#[test]
fn a_bound_section_restart_binds_the_mappings_choices() {
    let mut old = target("layers.2.link.pitch.yRestartEachSection", "Y Restart");
    old["kind"] = json!("bool");
    let document = upgraded_once(patch_with(old), "restart kind");
    for target in labeled_targets(&document) {
        assert_eq!(target["kind"], "enum");
        assert_eq!(target["options"], json!(["continue", "repeat"]));
    }
}

#[test]
fn behavior_seed_becomes_pattern_and_midi_drum_duration_becomes_gate() {
    let document = upgraded_once(
        json!({ "runtimeConfig": {
            "layers": [
                { "build": {
                    "behaviorId": "clave",
                    "behaviorConfig": { "seed": 34 },
                    "savedState": { "kind": "clave", "seed": 34, "phase": 3 },
                    "behaviorConfigHistory": { "clave": { "seed": 34 }, "euclid": { "seed": 12 } },
                } },
                { "build": { "behaviorId": "life", "behaviorConfig": null, "savedState": null } },
            ],
            "instruments": [{ "midiDrum": { "durationMs": 0 } }, { "midiDrum": { "durationMs": 500 } }],
        } }),
        "seed and duration",
    );
    let runtime = &document["runtimeConfig"];
    assert_eq!(
        runtime["layers"][0]["build"],
        json!({
            "behaviorId": "clave",
            "behaviorConfig": { "pattern": 34 },
            "savedState": { "kind": "clave", "pattern": 34, "phase": 3 },
            "behaviorConfigHistory": { "clave": { "pattern": 34 }, "euclid": { "pattern": 12 } },
        })
    );
    assert_eq!(runtime["layers"][1]["build"]["behaviorConfig"], Value::Null);
    assert_eq!(
        runtime["instruments"],
        json!([{ "midiDrum": { "gateMs": 0 } }, { "midiDrum": { "gateMs": 500 } }])
    );
}

#[test]
fn a_value_already_at_the_new_key_wins_over_the_old_one() {
    let document = upgraded_once(
        json!({ "runtimeConfig": {
            "layers": [{
                "link": {
                    "pitch": { "xSteps": 2, "yRestartEachSection": false },
                    "x": old_axis(true, 5, true),
                    "y": old_axis(true, -3, true),
                },
                "build": { "behaviorConfig": { "seed": 7, "pattern": 9 } },
            }],
            "instruments": [{
                "midiDrum": { "durationMs": 300, "gateMs": 0 },
                "mixer": { "panPos": 4, "pan": 20 },
            }],
            "mixer": { "buses": [{ "panPos": 0, "pan": 32 }] },
        } }),
        "mixed shapes",
    );
    let runtime = &document["runtimeConfig"];
    assert_eq!(
        runtime["layers"][0]["link"],
        json!({
            "pitch": {
                "xSteps": 2,
                "ySteps": -3,
            },
            "scanMapping": "continue",
            "x": { "velocity": { "enabled": false } },
            "y": { "velocity": { "enabled": false } },
        })
    );
    assert_eq!(
        runtime["layers"][0]["build"]["behaviorConfig"],
        json!({ "pattern": 9 })
    );
    assert_eq!(
        runtime["instruments"][0]["midiDrum"],
        json!({ "gateMs": 0 })
    );
    assert_eq!(runtime["instruments"][0]["mixer"], json!({ "pan": 20 }));
    assert_eq!(runtime["mixer"]["buses"][0], json!({ "pan": 32 }));
}

#[test]
fn instrument_and_bus_pan_pos_becomes_pan() {
    let document = upgraded_once(
        json!({ "runtimeConfig": {
            "instruments": [
                { "mixer": { "volume": 100, "panPos": 4, "route": "direct" } },
                { "mixer": { "volume": 45, "panPos": 28, "route": "fx_bus_1" } },
            ],
            "mixer": {
                "buses": [{ "volumePct": 100, "panPos": 0 }, { "panPos": 32 }],
                "master": { "slots": [] },
            },
        } }),
        "pan",
    );
    let runtime = &document["runtimeConfig"];
    assert_eq!(
        runtime["instruments"],
        json!([
            { "mixer": { "volume": 100, "pan": 4, "route": "direct" } },
            { "mixer": { "volume": 45, "pan": 28, "route": "fx_bus_1" } },
        ])
    );
    assert_eq!(
        runtime["mixer"],
        json!({
            "buses": [{ "volumePct": 100, "pan": 0 }, { "pan": 32 }],
            "master": { "slots": [] },
        })
    );
}

#[test]
fn clicks_on_a_dropped_reset_action_come_unbound_and_a_bound_reset_restarts_its_layer() {
    let click = |action_type: &str, layer: u64| json!({ "kind": "behavior_action", "actionType": action_type, "layer": layer });
    let document = upgraded_once(
        json!({ "runtimeConfig": {
            "activeLayerIndex": 2,
            "auxBindings": {
                "aux1": { "turnKey": null, "pressAction": click("reseedEcosystem", 4) },
                "aux2": { "turnKey": null, "pressAction": { "kind": "reset_behavior" } },
                "aux3": { "turnKey": null, "pressAction": click("reseedStars", 4) },
                "aux4": { "turnKey": null, "pressAction": click("clearInk", 3) },
            },
            "shiftAuxBindings": {
                "aux1": { "turnKey": null, "pressAction": click("resetTerrain", 1) },
            },
            "faders": { "tiles": [{
                "type": "action",
                "action": click("seedFlock", 6),
                "shiftAction": { "kind": "reset_behavior", "layer": 5 },
            }, {
                "type": "action",
                "action": click("clearStars", 4),
                "shiftAction": click("clearChemicals", 1),
            }] },
        } }),
        "reset clicks",
    );
    let runtime = &document["runtimeConfig"];
    let restart = |layer: u64| json!({ "kind": "restart_layer", "layer": layer });
    let aux = &runtime["auxBindings"];
    assert_eq!(aux["aux1"]["pressAction"], Value::Null);
    assert_eq!(aux["aux2"]["pressAction"], restart(2));
    assert_eq!(aux["aux3"]["pressAction"], click("reseedStars", 4));
    assert_eq!(
        runtime["shiftAuxBindings"]["aux1"]["pressAction"],
        Value::Null
    );
    let tile = &runtime["faders"]["tiles"][0];
    assert_eq!(tile["action"], Value::Null);
    assert_eq!(tile["shiftAction"], restart(5));
    assert_eq!(aux["aux4"]["pressAction"], click("clearGrid", 3));
    let tile = &runtime["faders"]["tiles"][1];
    assert_eq!(tile["action"], click("clearGrid", 4));
    assert_eq!(tile["shiftAction"], click("clearGrid", 1));
}
