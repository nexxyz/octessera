//! Reads a behavior config or saved state one field at a time and leniently: a field that is
//! missing, null or of the wrong kind takes its default and leaves every other field as saved.
use super::grid_transitions::TILE_COUNT;
use crate::behavior::TileTriggerType;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub fn serialize<T: Serialize>(state: &T) -> Result<Value, String> {
    serde_json::to_value(state).map_err(|error| error.to_string())
}

pub fn deserialize<T: for<'de> Deserialize<'de>>(data: Value) -> Result<T, String> {
    serde_json::from_value(data).map_err(|error| error.to_string())
}

/// Saved trigger types fitted to the grid: missing tiles are `None`, extra ones dropped.
pub(crate) fn restore_trigger_types(saved: Option<Vec<TileTriggerType>>) -> Vec<TileTriggerType> {
    let mut triggers = saved.unwrap_or_default();
    triggers.resize(TILE_COUNT, TileTriggerType::None);
    triggers
}

pub(crate) fn restore_trigger_values(saved: Option<&[Value]>) -> Vec<TileTriggerType> {
    restore_trigger_types(saved.map(|values| {
        values
            .iter()
            .map(|value| TileTriggerType::deserialize(value).unwrap_or(TileTriggerType::None))
            .collect()
    }))
}

/// The field `key`, or `None` when `data` has no such field or holds null there.
pub(crate) fn field<'a>(data: &'a Value, key: &str) -> Option<&'a Value> {
    data.get(key).filter(|value| !value.is_null())
}

/// The items of the array field `key`, or `None` when it is missing, null or not an array, so a
/// corrupt array reads as no saved array at all; see `present_array_items` for the other rule.
pub(crate) fn array_items<'a>(data: &'a Value, key: &str) -> Option<&'a [Value]> {
    field(data, key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
}

/// The items of the field `key` whenever it is there at all, even null: a corrupt array reads as a
/// saved empty one, unlike `array_items`, so a behavior that reseeds without a saved array does not.
pub(crate) fn present_array_items<'a>(data: &'a Value, key: &str) -> Option<&'a [Value]> {
    data.get(key)
        .map(|value| value.as_array().map_or(&[][..], Vec::as_slice))
}

pub(crate) fn text_field<'a>(data: &'a Value, key: &str) -> Option<&'a str> {
    field(data, key).and_then(Value::as_str)
}

/// A whole number capped at `max`; `default` when it is missing, negative or not whole.
pub(crate) fn capped_field(data: &Value, key: &str, default: u8, max: u8) -> u8 {
    field(data, key)
        .and_then(Value::as_u64)
        .map_or(default, |value| value.min(u64::from(max)) as u8)
}

/// A whole number clamped to `min..=max`, a negative one to `min`; `default` when it is missing
/// or not whole.
pub(crate) fn number_field(data: &Value, key: &str, default: u64, min: u64, max: u64) -> u64 {
    let Some(value) = field(data, key) else {
        return default;
    };
    match (value.as_i64(), value.as_u64()) {
        (Some(value), _) if value < 0 => min,
        (_, Some(value)) => value.clamp(min, max),
        _ => default,
    }
}
