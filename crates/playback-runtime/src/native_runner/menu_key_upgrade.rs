//! After 0.10.0 the layer's Reset became Restart Layer, and every click bound to it follows; X and
//! Y Restart became one Mapping in Scanning, at the value the saved Scan Axis used, and a target on
//! the used one follows with its label. The Build actions that clear a behavior's grid became one
//! Clear Grid. 0.10.0 stepped a scanning layer's behavior at the Scan Unit, whatever its saved Step
//! Rate, so that is the Step Rate it loads with.

use super::json_path::{for_each_object, for_each_value};
use super::ScanMapping;
use serde_json::{json, Map, Value};

/// A moved target row: its old key, its new key with the same `*` segments, then its old and
/// new label.
const MOVED_TARGET_KEYS: &[(&str, &str, &str, &str)] = &[
    (
        "layers.*.link.pitch.xRestartEachSection",
        "layers.*.link.scanMapping",
        "X Restart",
        "Mapping",
    ),
    (
        "layers.*.link.pitch.yRestartEachSection",
        "layers.*.link.scanMapping",
        "Y Restart",
        "Mapping",
    ),
];

/// Target rows that went: a target on one loads with none.
const RETIRED_TARGET_KEYS: &[&str] = &[
    "layers.*.link.pitch.velocityLevels.*",
    "layers.*.link.triggerProbabilityNoteOffs",
    "sound.velocityScalePct",
    "sound.velocityCurve",
];

/// Build actions that became one Clear Grid.
const CLEAR_GRID_ACTIONS: &[&str] = &["clearStars", "clearInk", "clearChemicals"];

/// Where a patch saves a target with its label, from `runtimeConfig`. Every place, also those no
/// conversion has needed yet.
pub(super) const LABELED_TARGETS: &[&[&str]] = &[
    &["faders", "sliders", "*", "target"],
    &["faders", "sliders", "*", "shiftTarget"],
    &["linkLfos", "*", "target"],
    &["midiCcMappings", "*", "target"],
    &["xy", "x"],
    &["xy", "y"],
    &["layers", "*", "paramMods", "x", "*"],
    &["layers", "*", "paramMods", "y", "*"],
    &["layers", "*", "paramMods", "intensity", "*"],
    &["layers", "*", "paramMods", "pitchWheel", "*"],
    &["layers", "*", "paramMods", "modWheel", "*"],
    &["layers", "*", "paramMods", "pressure", "*"],
];

pub(super) fn upgrade_menu_keys(document: &mut Value) {
    let Some(runtime) = document.get_mut("runtimeConfig") else {
        return;
    };
    let idle_restarts = idle_section_restarts(runtime);
    for_each_object(runtime, &["layers", "*"], &mut |layer| {
        step_scanning_world_at_its_scan_unit(layer);
    });
    for_each_object(runtime, &["layers", "*", "link"], &mut |link| {
        join_section_restarts(link);
    });
    for path in LABELED_TARGETS {
        for_each_value(runtime, path, &mut |target| {
            upgrade_target(target, &idle_restarts);
        });
    }
    let upgrade_click = |object: &mut Map<String, Value>, field: &str| {
        if let Some(Value::Object(action)) = object.get_mut(field) {
            name_restart_layer(action);
            name_clear_grid(action);
        }
    };
    for bank in ["auxBindings", "shiftAuxBindings"] {
        for_each_object(runtime, &[bank], &mut |bank| {
            for binding in bank.values_mut().filter_map(Value::as_object_mut) {
                upgrade_key_field(binding, "turnKey", &idle_restarts);
                upgrade_click(binding, "pressAction");
            }
        });
    }
    for_each_object(runtime, &["faders", "tiles", "*"], &mut |tile| {
        upgrade_key_field(tile, "target", &idle_restarts);
        upgrade_click(tile, "action");
        upgrade_click(tile, "shiftAction");
    });
}

/// A click bound to the layer's Reset restarts its layer.
fn name_restart_layer(action: &mut Map<String, Value>) {
    if action.get("kind") == Some(&json!("reset_behavior")) {
        action.insert("kind".into(), "restart_layer".into());
    }
}

/// A click bound to a behavior's own clear action clears its grid under the shared id.
fn name_clear_grid(action: &mut Map<String, Value>) {
    let action_type = action.get("actionType").and_then(Value::as_str);
    if action_type.is_some_and(|action_type| CLEAR_GRID_ACTIONS.contains(&action_type)) {
        action.insert("actionType".into(), "clearGrid".into());
    }
}

/// Each layer's section restart on the axis its saved Scan Axis does not split. It
/// did nothing, so a target on it goes, where one kept beside the other restart's would claim
/// Mapping twice.
fn idle_section_restarts(runtime: &Value) -> Vec<String> {
    let layers = runtime.get("layers").and_then(Value::as_array);
    let layers = layers.into_iter().flatten().enumerate();
    layers
        .filter_map(|(index, layer)| {
            let axis = match layer.pointer("/link/scanAxis")?.as_str()? {
                "rows" => "y",
                _ => "x",
            };
            Some(format!(
                "layers.{index}.link.pitch.{axis}RestartEachSection"
            ))
        })
        .collect()
}

/// A scanning layer that still holds its section restarts is one 0.10.0 or older saved.
fn step_scanning_world_at_its_scan_unit(layer: &mut Map<String, Value>) {
    let Some(link) = layer.get("link") else {
        return;
    };
    let old = ["xRestartEachSection", "yRestartEachSection"]
        .iter()
        .any(|key| link["pitch"].get(key).is_some());
    if !old || link["scanMode"] != "scanning" {
        return;
    }
    let Some(scan_unit) = link.get("scanUnit").cloned() else {
        return;
    };
    if let Some(step_rate) = layer
        .get_mut("build")
        .and_then(|build| build.get_mut("stepRate"))
    {
        *step_rate = scan_unit;
    }
}

/// Joins an X and a Y section restart into the scan's Mapping: Repeat where the saved Scan Axis
/// restarted its sections.
fn join_section_restarts(link: &mut Map<String, Value>) {
    let used = match link.get("scanAxis").and_then(Value::as_str) {
        Some("rows") => "xRestartEachSection",
        _ => "yRestartEachSection",
    };
    let Some(pitch) = link.get_mut("pitch").and_then(Value::as_object_mut) else {
        return;
    };
    let restarts =
        ["xRestartEachSection", "yRestartEachSection"].map(|key| (key == used, pitch.remove(key)));
    if let Some(restart) = restarts
        .into_iter()
        .find_map(|(used, restart)| restart.filter(|_| used))
    {
        let mapping = if restart == json!(true) {
            ScanMapping::Repeat
        } else {
            ScanMapping::Continue
        };
        link.entry("scanMapping")
            .or_insert_with(|| json!(mapping.wire_name()));
    }
}

/// A saved target: on a moved row it takes the new key, and the new label where it still holds the
/// old one; on a retired row it goes.
fn upgrade_target(target: &mut Value, idle_restarts: &[String]) {
    let Some(object) = target.as_object_mut() else {
        return;
    };
    let Some(key) = object.get("key").and_then(Value::as_str) else {
        return;
    };
    if is_retired(key, idle_restarts) {
        *target = Value::Null;
        return;
    }
    let Some((moved, old, new)) =
        MOVED_TARGET_KEYS
            .iter()
            .find_map(|(old_key, new_key, old, new)| {
                Some((moved_key(old_key, new_key, key)?, old, new))
            })
    else {
        return;
    };
    // A switch became a choice.
    object.insert("kind".into(), "enum".into());
    object.insert(
        "options".into(),
        json!(ScanMapping::ALL.map(ScanMapping::wire_name)),
    );
    object.insert("key".into(), Value::from(moved));
    if object.get("label").and_then(Value::as_str) == Some(*old) {
        object.insert("label".into(), Value::from(*new));
    }
}

/// A saved key alone, as an Aux turn or a Faders tile holds it.
fn upgrade_key_field(object: &mut Map<String, Value>, field: &str, idle_restarts: &[String]) {
    let Some(key) = object.get(field).and_then(Value::as_str) else {
        return;
    };
    let upgraded = if is_retired(key, idle_restarts) {
        Value::Null
    } else if let Some(moved) = MOVED_TARGET_KEYS
        .iter()
        .find_map(|(old_key, new_key, ..)| moved_key(old_key, new_key, key))
    {
        Value::from(moved)
    } else {
        return;
    };
    object.insert(field.into(), upgraded);
}

fn is_retired(key: &str, idle_restarts: &[String]) -> bool {
    idle_restarts.iter().any(|idle| idle == key)
        || RETIRED_TARGET_KEYS
            .iter()
            .any(|pattern| key_matches(pattern, key))
}

/// `key` on `old_key`'s row as `new_key` names it, with the same `*` segments.
fn moved_key(old_key: &str, new_key: &str, key: &str) -> Option<String> {
    let mut wildcards = wildcard_segments(old_key, key)?.into_iter();
    let moved = new_key
        .split('.')
        .map(|step| match step {
            "*" => wildcards.next().unwrap_or(step),
            _ => step,
        })
        .collect::<Vec<_>>();
    Some(moved.join("."))
}

fn key_matches(pattern: &str, key: &str) -> bool {
    wildcard_segments(pattern, key).is_some()
}

/// The segments of `key` that `pattern`'s `*` steps stand for, when `key` matches it.
fn wildcard_segments<'a>(pattern: &str, key: &'a str) -> Option<Vec<&'a str>> {
    let mut segments = key.split('.');
    let mut wildcards = Vec::new();
    for step in pattern.split('.') {
        let segment = segments.next()?;
        match step {
            "*" => wildcards.push(segment),
            _ if step == segment => {}
            _ => return None,
        }
    }
    segments.next().is_none().then_some(wildcards)
}

#[cfg(test)]
mod tests;
