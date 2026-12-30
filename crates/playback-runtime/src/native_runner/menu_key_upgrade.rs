//! 0.9.0 renamed and moved menu rows. Loading a patch saved before then moves its Pitch Steps
//! into Note Mapping (an axis whose Pitch Steps was off gets Steps 0), its behavior Seed to
//! Pattern, its MIDI Drum Duration to Gate and its instrument and bus Pan Pos to Pan, and points
//! every saved target at the moved rows.
//! LFO, MIDI CC In, Fader slider, XY and Link slot targets save their row's label too: each takes
//! the new one, only where it still holds the old one.
//! After 0.10.0 the layer's Reset became Restart Layer, and every click bound to it follows; X and
//! Y Restart became one Mapping in Scanning, at the value the saved Scan Axis used.
//! 0.9.6 dropped the Build actions that only did what the layer's Reset does, and gave every bound
//! Reset its layer: an Aux click or Faders tile bound to one of them, or to a Reset without a
//! layer (which reset the active layer), resets its layer, the saved active layer for the latter.

use super::json_path::{for_each_object, for_each_value};
use super::ScanMapping;
use serde_json::{json, Map, Value};

const BEHAVIOR_ROW: &str = "layers.*.build.behaviorConfig.*";

/// A renamed target row: its key, where `*` stands for any one key segment, then its old and
/// new label.
const RENAMED_TARGET_LABELS: &[(&str, &str, &str)] = &[
    ("play.fx.target", "Target", "Insert"),
    ("layers.*.link.pitch.scale", "Set", "Scale"),
    (BEHAVIOR_ROW, "Spawn Interval", "Interval"),
    (BEHAVIOR_ROW, "Seed Interval", "Interval"),
    (BEHAVIOR_ROW, "Drop Interval", "Interval"),
    (BEHAVIOR_ROW, "Impulse Interval", "Interval"),
    (BEHAVIOR_ROW, "Spawn Step", "Step"),
    (BEHAVIOR_ROW, "Seed Step", "Step"),
    (BEHAVIOR_ROW, "Spawn Count", "Count"),
];

/// A moved target row: its old key, its new key with the same `*` segments, then its old and
/// new label.
const MOVED_TARGET_KEYS: &[(&str, &str, &str, &str)] = &[
    (
        "layers.*.link.x.pitch.steps",
        "layers.*.link.pitch.xSteps",
        "Steps",
        "X Steps",
    ),
    (
        "layers.*.link.y.pitch.steps",
        "layers.*.link.pitch.ySteps",
        "Steps",
        "Y Steps",
    ),
    (
        "layers.*.link.x.pitch.restartEachSection",
        "layers.*.link.scanMapping",
        "Restart Section",
        "Mapping",
    ),
    (
        "layers.*.link.y.pitch.restartEachSection",
        "layers.*.link.scanMapping",
        "Restart Section",
        "Mapping",
    ),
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
    (
        "layers.*.build.behaviorConfig.seed",
        "layers.*.build.behaviorConfig.pattern",
        "Seed",
        "Pattern",
    ),
    (
        "instruments.*.mixer.panPos",
        "instruments.*.mixer.pan",
        "Pan Pos",
        "Pan",
    ),
    (
        "mixer.buses.*.panPos",
        "mixer.buses.*.pan",
        "Pan Pos",
        "Pan",
    ),
];

/// Target rows that went: a target on one loads with none.
const RETIRED_TARGET_KEYS: &[&str] = &[
    "layers.*.link.x.pitch.enabled",
    "layers.*.link.y.pitch.enabled",
    "layers.*.link.pitch.tile.level",
    "layers.*.link.pitch.velocityLevels.*",
    "layers.*.link.triggerProbabilityNoteOffs",
    "sound.velocityScalePct",
    "sound.velocityCurve",
];

/// Build actions that went in 0.9.6 because the layer's Reset does the same.
const RESET_ACTIONS: &[&str] = &[
    "reseedEcosystem",
    "seedFlock",
    "resetOrbit",
    "resetBlobs",
    "restartMaze",
    "resetTerrain",
];

/// Build actions that became one Clear Grid.
const CLEAR_GRID_ACTIONS: &[&str] = &["clearStars", "clearInk", "clearChemicals"];

/// Where a patch saves a target with its label, from `runtimeConfig`.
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
    for_each_object(runtime, &["layers", "*", "link"], &mut |link| {
        move_pitch_steps(link);
        join_section_restarts(link);
    });
    for part in ["behaviorConfig", "savedState"] {
        for_each_object(runtime, &["layers", "*", "build", part], &mut |config| {
            rename_field(config, "seed", "pattern");
        });
    }
    let history = ["layers", "*", "build", "behaviorConfigHistory"];
    for_each_object(runtime, &history, &mut |history| {
        for config in history.values_mut().filter_map(Value::as_object_mut) {
            rename_field(config, "seed", "pattern");
        }
    });
    for_each_object(runtime, &["instruments", "*", "midiDrum"], &mut |drum| {
        rename_field(drum, "durationMs", "gateMs");
    });
    for path in [&["instruments", "*", "mixer"][..], &["mixer", "buses", "*"]] {
        for_each_object(runtime, path, &mut |mixer| {
            rename_field(mixer, "panPos", "pan")
        });
    }
    for path in LABELED_TARGETS {
        for_each_value(runtime, path, &mut |target| {
            upgrade_target(target, &idle_restarts);
        });
    }
    let active_layer = runtime.get("activeLayerIndex").cloned().unwrap_or(json!(0));
    let upgrade_click = |object: &mut Map<String, Value>, field: &str| {
        if object.get(field).is_some_and(is_dropped_reset_click) {
            object.insert(field.into(), Value::Null);
        } else if let Some(Value::Object(action)) = object.get_mut(field) {
            name_restart_layer(action, &active_layer);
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

/// A click bound to a Reset-like action 0.9.6 dropped: it loads unbound.
fn is_dropped_reset_click(action: &Value) -> bool {
    action.get("kind") == Some(&json!("behavior_action"))
        && action
            .get("actionType")
            .and_then(Value::as_str)
            .is_some_and(|action_type| RESET_ACTIONS.contains(&action_type))
}

/// A click bound to the layer's Reset restarts its layer; one bound without a layer restarts
/// `active_layer`, the layer it acted on.
fn name_restart_layer(action: &mut Map<String, Value>, active_layer: &Value) {
    if action.get("kind") == Some(&json!("reset_behavior")) {
        action.insert("kind".into(), "restart_layer".into());
        action
            .entry("layer")
            .or_insert_with(|| active_layer.clone());
    }
}

/// A click bound to a behavior's own clear action clears its grid under the shared id.
fn name_clear_grid(action: &mut Map<String, Value>) {
    let action_type = action.get("actionType").and_then(Value::as_str);
    if action_type.is_some_and(|action_type| CLEAR_GRID_ACTIONS.contains(&action_type)) {
        action.insert("actionType".into(), "clearGrid".into());
    }
}

/// Moves an axis's `pitch` block into the layer's Note Mapping `pitch`, where a value already
/// there wins, as a renamed field's does.
fn move_pitch_steps(link: &mut Map<String, Value>) {
    for axis in ["x", "y"] {
        let Some(Value::Object(old)) = link
            .get_mut(axis)
            .and_then(Value::as_object_mut)
            .and_then(|axis| axis.remove("pitch"))
        else {
            continue;
        };
        let pitch = link.entry("pitch").or_insert_with(|| json!({}));
        let Some(pitch) = pitch.as_object_mut() else {
            continue;
        };
        let steps = match old.get("enabled") {
            Some(Value::Bool(false)) => Some(json!(0)),
            _ => old.get("steps").cloned(),
        };
        if let Some(steps) = steps {
            pitch.entry(format!("{axis}Steps")).or_insert(steps);
        }
        if let Some(restart) = old.get("restartEachSection") {
            pitch
                .entry(format!("{axis}RestartEachSection"))
                .or_insert_with(|| restart.clone());
        }
    }
}

/// Both names of each layer's section restart on the axis its saved Scan Axis does not split. It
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
            Some([
                format!("layers.{index}.link.{axis}.pitch.restartEachSection"),
                format!("layers.{index}.link.pitch.{axis}RestartEachSection"),
            ])
        })
        .flatten()
        .collect()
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

fn rename_field(object: &mut Map<String, Value>, old: &str, new: &str) {
    if let Some(value) = object.remove(old) {
        object.entry(new).or_insert(value);
    }
}

/// A saved target: on a moved row it takes the new key, on a retired row it goes, and on a
/// renamed row it takes the new label.
fn upgrade_target(target: &mut Value, idle_restarts: &[String]) {
    let Some(object) = target.as_object_mut() else {
        return;
    };
    let Some(key) = object.get("key").and_then(Value::as_str).map(str::to_owned) else {
        return;
    };
    let key = key.as_str();
    let label = object
        .get("label")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let label = label.as_deref();
    if is_retired(key, idle_restarts) {
        *target = Value::Null;
        return;
    }
    let renamed = MOVED_TARGET_KEYS
        .iter()
        .find_map(|(old_key, new_key, old, new)| {
            let moved = moved_key(old_key, new_key, key)?;
            Some((Some(moved), (label == Some(*old)).then_some(*new)))
        })
        .or_else(|| {
            RENAMED_TARGET_LABELS
                .iter()
                .find(|(pattern, old, _)| label == Some(*old) && key_matches(pattern, key))
                .map(|(_, _, new)| (None, Some(*new)))
        });
    let Some((moved, new_label)) = renamed else {
        return;
    };
    if let Some(moved) = moved {
        // A switch became a choice.
        if moved.ends_with(".link.scanMapping") {
            object.insert("kind".into(), "enum".into());
            object.insert(
                "options".into(),
                json!(ScanMapping::ALL.map(ScanMapping::wire_name)),
            );
        }
        object.insert("key".into(), Value::from(moved));
    }
    if let Some(new_label) = new_label {
        object.insert("label".into(), Value::from(new_label));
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
