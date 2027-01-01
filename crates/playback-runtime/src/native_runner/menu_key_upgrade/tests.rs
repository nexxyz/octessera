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

fn upgraded_once(mut document: Value, case: &str) -> Value {
    upgrade_menu_keys(&mut document);
    let upgraded = document.clone();
    upgrade_menu_keys(&mut document);
    assert_eq!(document, upgraded, "{case}: a second pass changes nothing");
    document
}

#[test]
fn other_rows_and_labels_stay() {
    for (key, label) in [
        ("instruments.0.synth.filter.cutoffHz", "Cutoff"),
        ("layers.1.link.pitch.scale", "Scale"),
        ("layers.1.link.pitch.xRestartEachSection.x", "X Restart"),
        ("sound.velocityCurves", "Vel Curve"),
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
            "layers.0.link.pitch.xRestartEachSection",
            "layers.0.link.scanMapping",
            "X Restart",
            "Mapping",
        ),
        (
            "layers.7.link.pitch.yRestartEachSection",
            "layers.7.link.scanMapping",
            "Y Restart",
            "Mapping",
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
        patch_with(target("layers.1.link.pitch.yRestartEachSection", "Y Pitch")),
        "custom label",
    );
    for target in labeled_targets(&document) {
        assert_eq!(target["key"], "layers.1.link.scanMapping");
        assert_eq!(target["label"], "Y Pitch");
    }
}

#[test]
fn every_target_on_a_retired_link_row_loads_with_none() {
    for (key, label) in [
        ("layers.2.link.pitch.velocityLevels.high", "High"),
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
fn a_saved_mapping_wins_over_an_old_restart() {
    let document = upgraded_once(
        json!({ "runtimeConfig": { "layers": [{ "link": {
            "scanAxis": "rows",
            "scanMapping": "continue",
            "pitch": { "xRestartEachSection": true },
        } }] } }),
        "mixed shapes",
    );
    assert_eq!(
        document["runtimeConfig"]["layers"][0]["link"],
        json!({ "scanAxis": "rows", "scanMapping": "continue", "pitch": {} })
    );
}

#[test]
fn a_bound_reset_restarts_its_layer_and_a_bound_clear_action_clears_the_grid() {
    let click = |action_type: &str, layer: u64| json!({ "kind": "behavior_action", "actionType": action_type, "layer": layer });
    let document = upgraded_once(
        json!({ "runtimeConfig": {
            "auxBindings": {
                "aux2": { "turnKey": null, "pressAction": { "kind": "reset_behavior", "layer": 2 } },
                "aux3": { "turnKey": null, "pressAction": click("reseedStars", 4) },
                "aux4": { "turnKey": null, "pressAction": click("clearInk", 3) },
            },
            "shiftAuxBindings": {
                "aux1": { "turnKey": null, "pressAction": click("clearInk", 1) },
            },
            "faders": { "tiles": [{
                "type": "action",
                "action": click("clearStars", 4),
                "shiftAction": { "kind": "reset_behavior", "layer": 5 },
            }, {
                "type": "action",
                "action": null,
                "shiftAction": click("clearChemicals", 1),
            }] },
        } }),
        "reset clicks",
    );
    let runtime = &document["runtimeConfig"];
    let restart = |layer: u64| json!({ "kind": "restart_layer", "layer": layer });
    let aux = &runtime["auxBindings"];
    assert_eq!(aux["aux2"]["pressAction"], restart(2));
    assert_eq!(aux["aux3"]["pressAction"], click("reseedStars", 4));
    assert_eq!(aux["aux4"]["pressAction"], click("clearGrid", 3));
    assert_eq!(
        runtime["shiftAuxBindings"]["aux1"]["pressAction"],
        click("clearGrid", 1)
    );
    let tiles = &runtime["faders"]["tiles"];
    assert_eq!(tiles[0]["action"], click("clearGrid", 4));
    assert_eq!(tiles[0]["shiftAction"], restart(5));
    assert_eq!(tiles[1]["shiftAction"], click("clearGrid", 1));
}

/// 0.10.0 stepped a scanning layer's world at its Scan Unit, so that is the Step Rate it loads with;
/// one that does not scan, and any layer saved since, keeps its own.
#[test]
fn a_scanning_layer_of_0_10_0_steps_at_its_scan_unit() {
    let old = json!({ "xRestartEachSection": false, "yRestartEachSection": true });
    for (scan_mode, pitch, step_rate) in [
        ("scanning", old.clone(), "1/16"),
        ("none", old, "1/1"),
        ("scanning", json!({}), "1/1"),
    ] {
        let case = format!("{scan_mode} {pitch}");
        let document = upgraded_once(
            json!({ "runtimeConfig": { "layers": [{
                "build": { "behaviorId": "sequencer", "stepRate": "1/1" },
                "link": {
                    "scanMode": scan_mode,
                    "scanUnit": "1/16",
                    "scanAxis": "columns",
                    "pitch": pitch,
                },
            }] } }),
            &case,
        );
        let layer = &document["runtimeConfig"]["layers"][0];
        assert_eq!(layer["build"]["stepRate"], step_rate, "{case}");
        assert_eq!(layer["link"]["scanUnit"], "1/16", "{case}");
    }
}
