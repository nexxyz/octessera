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

pub(crate) fn restore_trigger_values(saved: Option<Vec<Value>>) -> Vec<TileTriggerType> {
    restore_trigger_types(saved.map(|values| {
        values
            .into_iter()
            .map(|value| serde_json::from_value(value).unwrap_or(TileTriggerType::None))
            .collect()
    }))
}

pub(crate) fn array_field(data: &Value, key: &str) -> Option<Vec<Value>> {
    data.as_object().and_then(|object| {
        object
            .get(key)
            .map(|value| value.as_array().cloned().unwrap_or_default())
    })
}

pub(crate) fn number_field(
    data: &Value,
    key: &str,
    default: usize,
    min: usize,
    max: usize,
) -> usize {
    let Some(value) = data.as_object().and_then(|object| object.get(key)) else {
        return default;
    };
    if let Some(value) = value.as_i64() {
        return value.clamp(min as i64, max as i64) as usize;
    }
    value
        .as_u64()
        .map(|value| value.clamp(min as u64, max as u64) as usize)
        .unwrap_or(default)
}
