use super::canonical::{
    array_field, bool_field, enum_field, number_value, object_field, object_value, signed_field,
    string_field, unsigned_field, unsigned_value_range,
};
use super::Value;
use crate::native_menu::PlatformAction;
use crate::timing_units::LinkDelay;
use platform_core::{RangeMode, TriggerAction, INSTRUMENT_COUNT, LAYER_COUNT};
use serde_json::Map;

pub(super) fn validate_bindings(runtime: &Map<String, Value>) -> Result<(), String> {
    for key in ["auxBindings", "shiftAuxBindings"] {
        let Some(bindings) = object_field(runtime, key, "runtimeConfig")? else {
            continue;
        };
        for (slot, value) in bindings {
            validate_aux_binding(value, &format!("runtimeConfig.{key}.{slot}"))?;
        }
    }
    Ok(())
}

fn validate_aux_binding(value: &Value, path: &str) -> Result<(), String> {
    if value.is_null() {
        return Ok(());
    }
    let binding = object_value(value, path)?;
    if let Some(turn_key) = binding.get("turnKey") {
        if let Some(turn_key) = turn_key.as_str() {
            if !super::super::supported_aux_turn_key(turn_key) {
                return Err(format!("{path}.turnKey is unsupported"));
            }
        } else if !turn_key.is_null() {
            return Err(format!("{path}.turnKey must be a string or null"));
        }
    }
    if let Some(action) = binding.get("pressAction") {
        validate_press_action(action, &format!("{path}.pressAction"))?;
    }
    Ok(())
}

/// A saved click action: an Aux click or a Faders action tile; null is no action.
pub(super) fn validate_press_action(action: &Value, action_path: &str) -> Result<(), String> {
    if action.is_null() {
        return Ok(());
    }
    let action = object_value(action, action_path)?;
    let kind = action
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{action_path}.kind must be a string"))?;
    match kind {
        "behavior_action" => {
            string_field(action, "actionType", action_path)?;
            if !action.contains_key("layer") {
                return Err(format!("{action_path}.layer is required"));
            }
            unsigned_field(action, "layer", action_path, 0, (LAYER_COUNT - 1) as u64)?;
        }
        "platform_effect" => {
            let wire = action
                .get("action")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{action_path}.action must be a string"))?;
            if PlatformAction::parse(wire).is_none() {
                return Err(format!("{action_path}.action has unknown value `{wire}`"));
            }
        }
        "instrument_clone" | "instrument_reset" => unsigned_field(
            action,
            "slot",
            action_path,
            0,
            (INSTRUMENT_COUNT - 1) as u64,
        )?,
        "reset_behavior" => {}
        _ => return Err(format!("{action_path}.kind has unknown value `{kind}`")),
    }
    Ok(())
}

pub(super) fn validate_binding_field(
    object: &Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<(), String> {
    if let Some(value) = object.get(key) {
        validate_binding_value(value, &format!("{path}.{key}"))?;
    }
    Ok(())
}

pub(super) fn validate_binding_value(value: &Value, path: &str) -> Result<(), String> {
    if value.is_null() {
        return Ok(());
    }
    let binding = object_value(value, path)?;
    let key = binding
        .get("key")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{path}.key must be a string"))?;
    if !super::super::supported_param_binding_key(key) {
        return Err(format!("{path}.key is unsupported"));
    }
    enum_field(binding, "kind", path, &["number", "enum", "bool"])?;
    if let Some(label) = binding.get("label") {
        if !label.is_null() && !label.is_string() {
            return Err(format!("{path}.label must be a string or null"));
        }
    }
    for key in ["min", "max", "step", "userMin", "userMax"] {
        if let Some(value) = binding.get(key) {
            number_value(value, &format!("{path}.{key}"), f64::MIN, f64::MAX)?;
        }
    }
    if let Some(options) = array_field(binding, "options", path, usize::MAX)? {
        for (index, value) in options.iter().enumerate() {
            if !value.is_string() {
                return Err(format!("{path}.options[{index}] must be a string"));
            }
        }
    }
    bool_field(binding, "invert", path)
}

pub(super) fn validate_mapping(mapping: &Map<String, Value>, path: &str) -> Result<(), String> {
    for key in ["activate", "stable", "deactivate"] {
        let Some(event) = object_field(mapping, key, path)? else {
            continue;
        };
        let event_path = format!("{path}.{key}");
        validate_slot_field(event, "slot", &event_path)?;
        enum_field(
            event,
            "action",
            &event_path,
            &TriggerAction::ALL.map(TriggerAction::wire_name),
        )?;
        enum_field(
            event,
            "delay",
            &event_path,
            &LinkDelay::ALL.map(LinkDelay::wire_name),
        )?;
        unsigned_field(event, "retriggerCount", &event_path, 0, 8)?;
    }
    Ok(())
}

/// An instrument slot under `key`, when present: an index or `none`.
pub(super) fn validate_slot_field(
    object: &Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<(), String> {
    let Some(slot) = object.get(key) else {
        return Ok(());
    };
    if slot.as_str() != Some("none")
        && slot
            .as_u64()
            .is_none_or(|value| value >= INSTRUMENT_COUNT as u64)
    {
        return Err(format!("{path}.{key} is outside the supported range"));
    }
    Ok(())
}

pub(super) fn validate_mapping_config(value: &Value) -> Result<(), String> {
    let object = object_value(value, "mappingConfig")?;
    for key in ["baseMidiNote", "startingMidiNote", "maxMidiNote"] {
        unsigned_field(object, key, "mappingConfig", 0, 127)?;
    }
    let base = object
        .get("baseMidiNote")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let starting = object
        .get("startingMidiNote")
        .and_then(Value::as_u64)
        .unwrap_or(base);
    let max = object
        .get("maxMidiNote")
        .and_then(Value::as_u64)
        .unwrap_or(127);
    if starting < base || starting > max || max < base {
        return Err("mappingConfig MIDI note range is invalid".into());
    }
    enum_field(
        object,
        "rangeMode",
        "mappingConfig",
        &RangeMode::ALL.map(RangeMode::wire_name),
    )?;
    let scale = object
        .get("scale")
        .and_then(Value::as_array)
        .ok_or_else(|| "mappingConfig.scale must be a non-empty array".to_string())?;
    if scale.is_empty() {
        return Err("mappingConfig.scale must not be empty".into());
    }
    for (index, value) in scale.iter().enumerate() {
        unsigned_value_range(value, &format!("mappingConfig.scale[{index}]"), 0, 11)?;
    }
    for key in ["rowStepDegrees", "columnStepDegrees"] {
        signed_field(object, key, "mappingConfig", -16, 16)?;
    }
    for key in ["activate", "deactivate", "stable"] {
        let target = object_field(object, key, "mappingConfig")?
            .ok_or_else(|| format!("mappingConfig.{key} must be an object"))?;
        let path = format!("mappingConfig.{key}");
        enum_field(target, "action", &path, &["none", "note_on", "note_off"])?;
        unsigned_field(target, "channel", &path, 0, 15)?;
        unsigned_field(target, "velocity", &path, 1, 127)?;
    }
    Ok(())
}
