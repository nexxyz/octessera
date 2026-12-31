//! Reads a behavior config or saved state one field at a time and leniently: a field that is
//! missing, null or of the wrong kind takes its default and leaves every other field as saved.
use super::grid_transitions::TILE_COUNT;
use crate::behavior::{BehaviorConfigItem, BehaviorConfigItemType, TileTriggerType};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub fn serialize<T: Serialize>(state: &T) -> Result<Value, String> {
    serde_json::to_value(state).map_err(|error| error.to_string())
}

/// Boids' and Orbit's count rows, which a world saved before it held them under their own names
/// keeps only as its `activeCount`.
const STATE_NAMES: [(&str, &str); 2] = [
    ("flockSize", "activeCount"),
    ("particleCount", "activeCount"),
];

/// The value a world or its save holds for the setting `key`: under its own name, else, for an
/// old Boids or Orbit save without its count row, as its `activeCount`. A live world always holds
/// the row; only a patch load filling the playing behavior's block from such a save reaches the
/// fallback, which keeps the saved count instead of the default.
pub fn world_setting<'a>(state: &'a Value, key: &str) -> Option<&'a Value> {
    state.get(key).or_else(|| {
        let (_, name) = STATE_NAMES.iter().find(|(setting, _)| *setting == key)?;
        state.get(*name)
    })
}

/// The fields of a saved state or config `saved` that a lenient read could not take and so left
/// at their defaults: each one there, not null, and of another JSON kind than the `loaded` state
/// holds under its name, or than its settings row in `menu` takes when the loaded state leaves
/// it out (a single-page Sequencer saves without its page rows), or a word none of its enum
/// row's options. A field neither the loaded state nor a row holds is not checked.
pub fn unreadable_fields(
    saved: &Value,
    loaded: &Value,
    menu: &[BehaviorConfigItem],
) -> Vec<String> {
    let (Value::Object(saved), Value::Object(_)) = (saved, loaded) else {
        return Vec::new();
    };
    saved
        .iter()
        .filter(|(key, value)| {
            let row = menu.iter().find(|item| item.key == **key);
            let not_an_option = row
                .and_then(|row| row.options.as_ref())
                .zip(value.as_str())
                .is_some_and(|(options, word)| !options.iter().any(|option| option == word));
            let kind = match row.map(|row| row.item_type) {
                Some(BehaviorConfigItemType::Number) => Value::from(0),
                Some(BehaviorConfigItemType::Bool) => Value::from(false),
                Some(BehaviorConfigItemType::Enum) => Value::from(""),
                Some(BehaviorConfigItemType::Action) | None => Value::Null,
            };
            not_an_option
                || world_setting(loaded, key)
                    .or(row.map(|_| &kind))
                    .is_some_and(|loaded| !reads_as(value, loaded))
        })
        .map(|(key, _)| key.clone())
        .collect()
}

/// Whether `value` reads as the kind `loaded` has, item by item and key by key: null reads as
/// missing, a null part of `loaded` takes any value, items past the loaded ones read as its first
/// (so an unreadable item the read left out at the end still counts), and a fraction is no whole
/// number.
fn reads_as(value: &Value, loaded: &Value) -> bool {
    match (value, loaded) {
        (Value::Null, _) | (_, Value::Null) => true,
        (Value::Number(value), Value::Number(loaded)) => loaded.is_f64() || !value.is_f64(),
        (Value::Array(items), Value::Array(loaded)) => {
            items.iter().enumerate().all(|(index, item)| {
                loaded
                    .get(index)
                    .or(loaded.first())
                    .is_none_or(|loaded| reads_as(item, loaded))
            })
        }
        (Value::Object(fields), Value::Object(loaded)) => fields
            .iter()
            .all(|(key, field)| loaded.get(key).is_none_or(|loaded| reads_as(field, loaded))),
        (Value::String(_), Value::String(_)) | (Value::Bool(_), Value::Bool(_)) => true,
        _ => false,
    }
}

/// The saved trigger types fitted to the grid: `None` for a tile whose own is missing or unreadable,
/// extra ones dropped.
pub(crate) fn saved_trigger_types(data: &Value) -> Vec<TileTriggerType> {
    let items = array_items(data, "triggerTypes").unwrap_or_default();
    let mut triggers: Vec<TileTriggerType> = items
        .iter()
        .map(|item| TileTriggerType::deserialize(item).unwrap_or(TileTriggerType::None))
        .collect();
    triggers.resize(TILE_COUNT, TileTriggerType::None);
    triggers
}

/// The field `key`, or `None` when `data` has no such field or holds null there.
pub(crate) fn field<'a>(data: &'a Value, key: &str) -> Option<&'a Value> {
    data.get(key).filter(|value| !value.is_null())
}

/// The items of the array field `key`, or `None` when it is missing, null or not an array.
pub(crate) fn array_items<'a>(data: &'a Value, key: &str) -> Option<&'a [Value]> {
    field(data, key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
}

/// One number per tile from the array field `key`, each capped at `max`; `default` for a tile whose
/// number is missing, negative or not whole.
pub(crate) fn tile_numbers(data: &Value, key: &str, default: u8, max: u8) -> Vec<u8> {
    let items = array_items(data, key).unwrap_or_default();
    let number = |item: &Value| {
        item.as_u64()
            .map_or(default, |number| number.min(u64::from(max)) as u8)
    };
    let mut numbers: Vec<u8> = items.iter().map(number).collect();
    numbers.resize(TILE_COUNT, default);
    numbers
}

/// One flag per tile from the array field `key`; false for a tile whose flag is missing or no bool.
pub(crate) fn tile_flags(data: &Value, key: &str) -> Vec<bool> {
    let items = array_items(data, key).unwrap_or_default();
    let mut flags: Vec<bool> = items
        .iter()
        .map(|item| item.as_bool().unwrap_or(false))
        .collect();
    flags.resize(TILE_COUNT, false);
    flags
}

pub(crate) fn text_field<'a>(data: &'a Value, key: &str) -> Option<&'a str> {
    field(data, key).and_then(Value::as_str)
}

/// The word the enum field `key` holds; `default` when it is missing or none of `options`.
pub(crate) fn option_field(data: &Value, key: &str, options: &[&str], default: &str) -> String {
    text_field(data, key)
        .filter(|word| options.contains(word))
        .unwrap_or(default)
        .into()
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
