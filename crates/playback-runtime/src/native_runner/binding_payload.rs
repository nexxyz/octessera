use super::fx_param_specs::{fx_param_spec, fx_slot_param_key};
use super::modulation::keys::{
    parse_fx_bus_binding_key, parse_global_fx_binding_key, parse_link_binding_key,
};
use super::*;
use crate::native_menu::section_labels::is_system_setting_key;

pub(super) fn param_binding_payload(binding: Option<&NativeParamBinding>) -> Value {
    let Some(binding) = binding else {
        return Value::Null;
    };
    let mut value = serde_json::Map::new();
    value.insert("key".into(), json!(binding.key));
    if let Some(label) = &binding.label {
        value.insert("label".into(), json!(label));
    }
    value.insert("kind".into(), json!(binding.kind));
    if let Some(min) = binding.min {
        value.insert("min".into(), binding_number(min));
    }
    if let Some(max) = binding.max {
        value.insert("max".into(), binding_number(max));
    }
    if let Some(step) = binding.step {
        value.insert("step".into(), binding_number(step));
    }
    if let Some(user_min) = binding.user_min {
        value.insert("userMin".into(), binding_number(user_min));
    }
    if let Some(user_max) = binding.user_max {
        value.insert("userMax".into(), binding_number(user_max));
    }
    if !binding.options.is_empty() {
        value.insert("options".into(), json!(binding.options));
    }
    value.insert("invert".into(), json!(binding.invert));
    Value::Object(value)
}

/// A binding bound as saved: a whole number as an integer (`255`, not `255.0`).
pub(super) fn binding_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

pub(super) fn param_mods_from_payload(payload: &Value) -> NativeParamMods {
    let mut mods = NativeParamMods::default();
    for source in ModulationAxis::ALL {
        *mods.slots_mut(source) = param_axis_bindings_from_payload(payload.get(source.wire_name()));
    }
    mods
}

pub(super) fn param_axis_bindings_from_payload(
    payload: Option<&Value>,
) -> Vec<Option<NativeParamBinding>> {
    let mut out = vec![None, None];
    if let Some(values) = payload.and_then(Value::as_array) {
        for (index, value) in values.iter().take(2).enumerate() {
            out[index] = param_binding_from_payload(value);
        }
    }
    out
}

pub(super) fn param_binding_from_payload(payload: &Value) -> Option<NativeParamBinding> {
    let key = payload.get("key")?.as_str()?.to_string();
    if !supported_param_binding_key(&key) {
        return None;
    }
    let kind = match payload.get("kind").and_then(Value::as_str) {
        Some("enum") => "enum",
        Some("bool") => "bool",
        _ => "number",
    }
    .to_string();
    let mut binding = NativeParamBinding {
        key,
        label: payload
            .get("label")
            .and_then(Value::as_str)
            .map(str::to_string),
        kind,
        min: payload.get("min").and_then(Value::as_f64),
        max: payload.get("max").and_then(Value::as_f64),
        step: payload.get("step").and_then(Value::as_f64),
        user_min: payload.get("userMin").and_then(Value::as_f64),
        user_max: payload.get("userMax").and_then(Value::as_f64),
        options: payload
            .get("options")
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        invert: payload
            .get("invert")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    sanitize_binding_user_range(&mut binding);
    Some(binding)
}

pub(super) fn sanitize_binding_user_range(binding: &mut NativeParamBinding) {
    if binding.kind != "number" {
        binding.user_min = None;
        binding.user_max = None;
        return;
    }
    if let Some(whole) =
        fx_slot_param_key(&binding.key).and_then(|(fx_type, field)| fx_param_spec(fx_type, field))
    {
        binding.min = Some(f64::from(whole.min));
        binding.max = Some(f64::from(whole.max));
    }
    let Some(target_min) = binding.min else {
        return;
    };
    let Some(target_max) = binding.max else {
        return;
    };
    let low = target_min.min(target_max);
    let high = target_min.max(target_max);
    let mut user_values = [binding.user_min, binding.user_max].into_iter().flatten();
    if user_values.clone().all(|value| value > high) || user_values.all(|value| value < low) {
        binding.user_min = None;
        binding.user_max = None;
        return;
    }
    binding.user_min = binding.user_min.map(|value| value.clamp(low, high));
    binding.user_max = binding.user_max.map(|value| value.clamp(low, high));
    if let (Some(user_min), Some(user_max)) = (binding.user_min, binding.user_max) {
        if user_min > user_max {
            binding.user_min = Some(user_max);
            binding.user_max = Some(user_min);
        }
    }
}

pub(super) fn supported_param_binding_key(key: &str) -> bool {
    if key == "randomSeed"
        || super::modulation::mapping_settings::mapping_setting_kind(key).is_some()
        || super::modulation::tempo::is_tempo_key(key)
        || key.starts_with("layers.") && key.ends_with(".algorithmStep")
        || super::sound_listening::parse_listen_to_key(key).is_some()
        || super::parse_behavior_setting_key(key).is_some()
    {
        return true;
    }
    if parse_link_binding_key(key).is_some()
        || parse_fx_bus_binding_key(key).is_some()
        || parse_global_fx_binding_key(key).is_some()
        || key.starts_with("play.fx.")
    {
        return true;
    }
    parse_instrument_binding_key(key)
        .is_some_and(|(_, field)| super::modulation::instrument_field_target(field).is_some())
}

/// Whether an Aux turn or a Faders tile may step `key`: mappings are for performance, so no
/// System setting is one.
pub(super) fn supported_aux_turn_key(key: &str) -> bool {
    !key.is_empty()
        && !key.contains("..")
        && !is_system_setting_key(key)
        && (supported_param_binding_key(key)
            || key.starts_with("layers.")
            || key.starts_with("instruments.")
            || key.starts_with("linkLfos.")
            || key.starts_with("mixer.")
            || key.starts_with("transport.")
            || key.starts_with("play.")
            || key.starts_with("midi"))
}
