//! 0.9.6 keyed each typed slot's params under its type's name. Loading a patch saved before then
//! moves the `params` of each bus and Global FX slot and of the Play FX editor under its type,
//! and each layer's `behaviorConfig` and `behaviorConfigHistory` into a block per behavior, and
//! points every saved target on one of those params at the typed key; a target on a param the
//! slot's type lacks did nothing and goes. A bus Delay's Time Mode becomes 0 (ms) or 1 (note) and
//! its Time Note an index of its note value, and a target on Time Note a number target that steps
//! through those indexes.

use super::behavior_settings::{behavior_setting_kind, full_behavior_block};
use super::fx_param_specs::fx_type_has_field;
use super::json_path::{for_each_object, for_each_value};
use super::menu_key_upgrade::LABELED_TARGETS;
use super::play_fx::config::play_fx_param_specs;
use crate::timing_units::NOTE_UNIT_OPTIONS;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// A slot's key prefix, the type it plays, and whether that type has a field.
type SlotTypes = BTreeMap<String, (String, fn(&str, &str) -> bool)>;

pub(super) fn upgrade_typed_slot_keys(document: &mut Value) {
    let Some(runtime) = document.get_mut("runtimeConfig") else {
        return;
    };
    let mut types = SlotTypes::new();
    move_params_under_types(runtime, &mut types);
    move_behavior_configs(runtime, &mut types);
    number_delay_times(runtime);
    for path in LABELED_TARGETS {
        for_each_value(runtime, path, &mut |target| {
            let upgraded = target
                .get("key")
                .and_then(Value::as_str)
                .and_then(|key| typed_key(&types, key));
            match upgraded {
                Some(Some(key)) => target["key"] = Value::from(key),
                Some(None) => *target = Value::Null,
                None => {}
            }
            number_delay_time_note_target(target);
        });
    }
    let upgrade_field = |object: &mut Map<String, Value>, field: &str| {
        let upgraded = object
            .get(field)
            .and_then(Value::as_str)
            .and_then(|key| typed_key(&types, key));
        if let Some(upgraded) = upgraded {
            object.insert(field.into(), upgraded.map_or(Value::Null, Value::from));
        }
    };
    for bank in ["auxBindings", "shiftAuxBindings"] {
        for_each_object(runtime, &[bank], &mut |bank| {
            for binding in bank.values_mut().filter_map(Value::as_object_mut) {
                upgrade_field(binding, "turnKey");
            }
        });
    }
    for_each_object(runtime, &["faders", "tiles", "*"], &mut |tile| {
        upgrade_field(tile, "target");
    });
}

/// Each bus Delay block's Time Mode as 0 or 1 and its Time Note as its index, active or kept.
fn number_delay_times(runtime: &mut Value) {
    for_each_object(runtime, &["mixer", "buses", "*"], &mut |bus| {
        for slot in bus.values_mut() {
            let Some(delay) = slot.get_mut("delay").and_then(Value::as_object_mut) else {
                continue;
            };
            let mode = match delay.get("timeMode").and_then(Value::as_str) {
                Some("ms") => Some(0),
                Some("note") => Some(1),
                _ => None,
            };
            if let Some(mode) = mode {
                delay.insert("timeMode".into(), json!(mode));
            }
            let note = delay.get("timeNote").and_then(Value::as_str);
            if let Some(index) =
                note.and_then(|note| NOTE_UNIT_OPTIONS.iter().position(|option| *option == note))
            {
                delay.insert("timeNote".into(), json!(index));
            }
        }
    });
}

/// A target on a bus Delay's Time Note chose among its notes; it now steps through their
/// indexes.
fn number_delay_time_note_target(target: &mut Value) {
    let on_time_note = target
        .get("key")
        .and_then(Value::as_str)
        .is_some_and(|key| key.starts_with("mixer.buses.") && key.ends_with(".delay.timeNote"));
    let Some(target) = target.as_object_mut().filter(|_| on_time_note) else {
        return;
    };
    if target.get("kind").and_then(Value::as_str) != Some("enum") {
        return;
    }
    target.insert("kind".into(), json!("number"));
    target.insert("min".into(), json!(0));
    target.insert("max".into(), json!(NOTE_UNIT_OPTIONS.len() - 1));
    target.insert("step".into(), json!(1));
    target.remove("options");
}

/// `key` on an old `params` or `behaviorConfig` row: the typed key when the slot's type has the
/// field, `None` when it does not. Any other key is no old row.
fn typed_key(types: &SlotTypes, key: &str) -> Option<Option<String>> {
    let (prefix, field) = key
        .split_once(".params.")
        .or_else(|| key.split_once(".behaviorConfig."))?;
    let (kind, has_field) = types.get(prefix)?;
    Some(has_field(kind, field).then(|| format!("{prefix}.{kind}.{field}")))
}

fn fx_field(kind: &str, field: &str) -> bool {
    kind != "none" && fx_type_has_field(kind, field)
}

fn play_fx_field(kind: &str, field: &str) -> bool {
    play_fx_param_specs(kind)
        .iter()
        .any(|spec| spec.key == field)
}

fn behavior_field(kind: &str, field: &str) -> bool {
    behavior_setting_kind(kind, field).is_some()
}

/// Moves each layer's active behavior config, and every config it remembers, to a block named
/// after its behavior, and records each layer's behavior in `types`.
fn move_behavior_configs(runtime: &mut Value, types: &mut SlotTypes) {
    let layers = runtime.get_mut("layers").and_then(Value::as_array_mut);
    for (index, layer) in layers.into_iter().flatten().enumerate() {
        let Some(build) = layer.get_mut("build").and_then(Value::as_object_mut) else {
            continue;
        };
        let kind = build
            .get("behaviorId")
            .and_then(Value::as_str)
            .unwrap_or("none")
            .to_string();
        types.insert(
            format!("layers.{index}.build"),
            (kind.clone(), behavior_field),
        );
        let active = build.remove("behaviorConfig");
        let history = build.remove("behaviorConfigHistory");
        if active.is_none() && history.is_none() {
            continue;
        }
        if let Some(Value::Object(history)) = history {
            for (behavior_id, config) in history.into_iter().filter(|(_, c)| c.is_object()) {
                build.entry(behavior_id).or_insert(config);
            }
        }
        if kind != "none" {
            // A null config read its settings from the saved world, so the world fills what the
            // config leaves out, and a remembered config the world never played does not.
            let config = active.filter(Value::is_object).unwrap_or(Value::Null);
            let block = full_behavior_block(&kind, &config, build.get("savedState"));
            build.insert(kind.clone(), block);
        }
    }
}

/// Moves the `params` of each FX slot and of the Play FX editor under its type's name, an empty
/// slot's away, and records each slot's type in `types`.
fn move_params_under_types(runtime: &mut Value, types: &mut SlotTypes) {
    let mut record = |prefix: String, slot: &mut Value, type_field: &str, has_field| {
        let Some(slot) = slot.as_object_mut() else {
            return;
        };
        let kind = slot
            .get(type_field)
            .and_then(Value::as_str)
            .unwrap_or("none")
            .to_string();
        if let Some(params) = slot.remove("params") {
            if kind != "none" {
                slot.entry(kind.clone()).or_insert(params);
            }
        }
        types.insert(prefix, (kind, has_field));
    };
    if let Some(selected) = runtime.pointer_mut("/playFx/selected") {
        record("play.fx".into(), selected, "fxType", play_fx_field);
    }
    let buses = runtime
        .pointer_mut("/mixer/buses")
        .and_then(Value::as_array_mut);
    for (bus, value) in buses.into_iter().flatten().enumerate() {
        for slot in 1..=super::state_types::FX_BUS_SLOT_COUNT {
            if let Some(object) = value.get_mut(format!("slot{slot}")) {
                record(
                    format!("mixer.buses.{bus}.slot{slot}"),
                    object,
                    "type",
                    fx_field,
                );
            }
        }
    }
    let master = runtime
        .pointer_mut("/mixer/master/slots")
        .and_then(Value::as_array_mut);
    for (index, slot) in master.into_iter().flatten().enumerate() {
        record(
            format!("mixer.master.slots.{index}"),
            slot,
            "type",
            fx_field,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::upgrade_typed_slot_keys;
    use crate::native_runner::behavior_settings::behavior_default_settings;
    use serde_json::json;

    #[test]
    fn an_old_behavior_config_moves_in_full_and_its_history_as_saved() {
        let mut document = json!({ "runtimeConfig": { "layers": [{ "build": {
            "behaviorId": "life",
            "behaviorConfig": { "spawnStep": 3 },
            "behaviorConfigHistory": { "bubbles": { "spawnStep": 2 } },
            "savedState": { "randomCellsPerTick": 2 }
        } }] } });
        upgrade_typed_slot_keys(&mut document);
        let build = &document["runtimeConfig"]["layers"][0]["build"];
        let life = build["life"].as_object().unwrap();
        let defaults = behavior_default_settings("life");
        let fields = defaults.as_object().unwrap();
        assert!(
            fields.keys().eq(life.keys()),
            "every Life setting: {life:?}"
        );
        assert_eq!(life["spawnStep"], 3);
        assert_eq!(life["randomCellsPerTick"], 2);
        for (field, value) in fields {
            if !["spawnStep", "randomCellsPerTick"].contains(&field.as_str()) {
                assert_eq!(&life[field], value, "{field} at its default");
            }
        }
        assert_eq!(build["bubbles"], json!({ "spawnStep": 2 }));
        assert!(build.get("behaviorConfig").is_none());
        assert!(build.get("behaviorConfigHistory").is_none());
    }

    #[test]
    fn old_fx_params_and_their_targets_move_under_the_slot_type() {
        let target = |key: &str| json!({ "key": key, "label": "Mix" });
        let mut document = json!({ "runtimeConfig": {
            "mixer": {
                "buses": [{
                    "slot1": { "type": "delay", "params": { "mixPct": 30 } },
                    "slot2": { "type": "none", "params": {} },
                    "slot3": { "type": "reverb", "params": { "decay": 0.5 } }
                }],
                "master": { "slots": [{ "type": "eq", "params": { "midQ": 2 } }] }
            },
            "playFx": { "selected": {
                "fxType": "freeze", "targetKey": "master", "params": { "mixPct": 80 }
            } },
            "auxBindings": {
                "aux1": { "turnKey": "mixer.buses.0.slot1.params.mixPct" },
                "aux2": { "turnKey": "play.fx.params.mixPct" },
                "aux3": { "turnKey": "play.fx.params.rateHz" }
            },
            "linkLfos": [
                { "target": target("mixer.master.slots.0.params.midQ") },
                { "target": target("mixer.buses.0.slot3.params.feedback") }
            ],
            "faders": { "tiles": [{ "target": "mixer.buses.0.slot2.params.mixPct" }] }
        }});
        upgrade_typed_slot_keys(&mut document);
        let once = document.clone();
        upgrade_typed_slot_keys(&mut document);
        assert_eq!(document, once, "a second pass changes nothing");
        let runtime = &document["runtimeConfig"];
        let bus = &runtime["mixer"]["buses"][0];
        assert_eq!(
            bus["slot1"],
            json!({ "type": "delay", "delay": { "mixPct": 30 } })
        );
        assert_eq!(bus["slot2"], json!({ "type": "none" }));
        assert_eq!(bus["slot3"]["reverb"]["decay"], 0.5);
        assert_eq!(runtime["mixer"]["master"]["slots"][0]["eq"]["midQ"], 2);
        assert_eq!(
            runtime["auxBindings"]["aux1"]["turnKey"],
            "mixer.buses.0.slot1.delay.mixPct"
        );
        assert_eq!(
            runtime["linkLfos"][0]["target"]["key"],
            "mixer.master.slots.0.eq.midQ"
        );
        assert_eq!(runtime["linkLfos"][1]["target"], json!(null));
        assert_eq!(runtime["faders"]["tiles"][0]["target"], json!(null));
        assert_eq!(
            runtime["playFx"]["selected"],
            json!({ "fxType": "freeze", "targetKey": "master", "freeze": { "mixPct": 80 } })
        );
        assert_eq!(
            runtime["auxBindings"]["aux2"]["turnKey"],
            "play.fx.freeze.mixPct"
        );
        assert_eq!(runtime["auxBindings"]["aux3"]["turnKey"], json!(null));
    }
}
