//! Every behavior, built by `init` and by `restore` from its played state with one field
//! hand-edited at a time, must load, save, draw and step exactly as recorded in `golden.txt`:
//! per behavior and edited field, one hash over its edits. An edit puts each odd value
//! in the field (out of range, negative, fractional, the wrong type, missing), shortens or
//! lengthens an array, replaces an array item, or moves a number nested in an array item. A
//! change to a clamp, a default or the handling of a stray value shows up as that field's line;
//! edits of the wrong JSON kind for the field hash on its own `wrong kind` line. No edit may
//! panic. On a mismatch the test prints the whole actual text, to paste over `golden.txt` once
//! the change is intended.
use super::{get_native_behavior, list_native_behavior_ids, NativeBehavior};
use crate::behavior::{BehaviorConfigItemType, BehaviorContext, DeviceInput};
use crate::behavior_random::LayerRandom;
use serde_json::{json, Value};
use std::fmt::Write;

/// Keys some behaviors read but do not save.
const UNSAVED_KEYS: [&str; 2] = ["triggerTypes", "mode"];
const GOLDEN: &str = include_str!("saved_state_load_golden/golden.txt");

fn field_values() -> Vec<Value> {
    vec![
        Value::Null,
        json!(true),
        json!("x"),
        json!(-1),
        json!(0),
        json!(1),
        json!(8),
        json!(99),
        json!(1000),
        json!(-99),
        json!(2.5),
        json!([]),
        json!([1]),
        json!({}),
        json!(["activate", "stable"]),
        json!(vec!["deactivate"; 70]),
    ]
}

fn item_values() -> Vec<Value> {
    vec![
        Value::Null,
        json!(true),
        json!("x"),
        json!(-5),
        json!(3),
        json!(1000),
        json!(2.5),
        json!("activate"),
        json!({}),
    ]
}

fn fnv1a(bytes: &[u8], mut hash: u64) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

fn canonical(value: &Value, text: &mut String) {
    match value {
        Value::Object(object) => {
            let mut keys: Vec<_> = object.keys().collect();
            keys.sort();
            text.push('{');
            for key in keys {
                write!(text, "{key:?}:").unwrap();
                canonical(&object[key], text);
                text.push(',');
            }
            text.push('}');
        }
        Value::Array(items) => {
            text.push('[');
            for item in items {
                canonical(item, text);
                text.push(',');
            }
            text.push(']');
        }
        other => text.push_str(&other.to_string()),
    }
}

fn played_state(behavior: NativeBehavior, seed: u64) -> Value {
    LayerRandom::new(Some(seed)).scope(|| {
        let mut context = BehaviorContext::new();
        let mut state = behavior.init(Value::Null).unwrap();
        for (x, y) in [(0, 0), (3, 3), (7, 0), (2, 7), (5, 4)] {
            state = behavior
                .on_input(state, DeviceInput::GridPress { x, y }, &mut context)
                .unwrap();
            state = behavior.on_tick(state, &mut context).unwrap();
        }
        behavior.serialize(&state).unwrap()
    })
}

/// What `behavior` makes of `data` through `init` or `restore`, and its next steps.
fn trace(behavior: NativeBehavior, data: Value, restore: bool, seed: u64) -> String {
    let run = || {
        let mut text = String::new();
        let state = if restore {
            behavior.deserialize(data)
        } else {
            behavior.init(data)
        };
        let mut state = match state {
            Ok(state) => state,
            Err(error) => return format!("error {error}"),
        };
        let mut context = BehaviorContext::new();
        for step in 0..5 {
            write!(text, "{state:?}|").unwrap();
            canonical(&behavior.serialize(&state).unwrap(), &mut text);
            writeln!(text, "|{:?}", behavior.render_model(&state).unwrap()).unwrap();
            state = if step == 2 {
                let input = DeviceInput::GridPress { x: 2, y: 5 };
                behavior.on_input(state, input, &mut context).unwrap()
            } else {
                behavior.on_tick(state, &mut context).unwrap()
            };
        }
        text
    };
    LayerRandom::new(Some(seed)).scope(run)
}

/// Names the behavior, the load and the save a panic while tracing them came from.
struct Loading<'a> {
    id: &'a str,
    restore: bool,
    data: &'a Value,
}

impl Drop for Loading<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let load = if self.restore { "restore" } else { "init" };
            eprintln!("{} panics at {load} of {} or after it", self.id, self.data);
        }
    }
}

fn numeric_keys(value: &Value, keys: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            for (name, field) in object {
                if field.is_number() {
                    keys.push(name.clone());
                }
                numeric_keys(field, keys);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| numeric_keys(item, keys)),
        _ => {}
    }
}

fn set_nested_numbers(value: &mut Value, target: &str, next: &Value) {
    match value {
        Value::Object(object) => {
            for (name, field) in object.iter_mut() {
                if name == target && field.is_number() {
                    *field = next.clone();
                } else {
                    set_nested_numbers(field, target, next);
                }
            }
        }
        Value::Array(items) => items
            .iter_mut()
            .for_each(|item| set_nested_numbers(item, target, next)),
        _ => {}
    }
}

/// Every hand edit of `key` in `saved`: each odd value in its place, and for an array a short, a
/// long and a single-item edit; for a number nested in array items, each odd value there.
fn edits(saved: &Value, key: &str, options: &[String]) -> Vec<Value> {
    let mut values = field_values();
    values.extend(options.iter().map(|option| json!(option)));
    values.push(json!("bogus"));
    let mut edits: Vec<Value> = values
        .into_iter()
        .map(|value| {
            let mut edited = saved.clone();
            edited[key] = value;
            edited
        })
        .collect();
    let mut missing = saved.clone();
    if let Some(object) = missing.as_object_mut() {
        object.remove(key);
    }
    edits.push(missing);
    if let Some(items) = saved.get(key).and_then(Value::as_array) {
        for length in [1, items.len().saturating_sub(1)] {
            let mut edited = saved.clone();
            edited[key] = Value::Array(items.iter().take(length).cloned().collect());
            edits.push(edited);
        }
        let mut long = items.clone();
        long.extend(items.iter().cloned());
        long.extend(items.first().cloned());
        let mut edited = saved.clone();
        edited[key] = Value::Array(long);
        edits.push(edited);
        if !items.is_empty() {
            for value in item_values() {
                let mut edited = saved.clone();
                edited[key][0] = value.clone();
                edited[key][items.len() / 2] = value;
                edits.push(edited);
            }
        }
    }
    edits
}

/// Whether `value` has the JSON kind of `reference`, item by item and key by key; a null item or
/// key matches only a null one, since a reader takes it for missing only as a whole field.
fn same_kind(value: &Value, reference: &Value) -> bool {
    match (value, reference) {
        (_, Value::Null) => true,
        (Value::Array(items), Value::Array(reference)) => reference
            .first()
            .is_none_or(|first| items.iter().all(|item| same_kind(item, first))),
        (Value::Object(object), Value::Object(reference)) => reference
            .iter()
            .all(|(key, field)| object.get(key).is_some_and(|value| same_kind(value, field))),
        (Value::Number(_), Value::Number(_))
        | (Value::String(_), Value::String(_))
        | (Value::Bool(_), Value::Bool(_)) => true,
        _ => false,
    }
}

/// What a value of `key` looks like in a save: the saved value, or for a key the played state
/// does not save, an example of its kind.
fn reference_value(saved: &Value, key: &str, options: &[String]) -> Value {
    match saved.get(key) {
        Some(value) => value.clone(),
        None if key == "triggerTypes" => json!(["none"]),
        None if key == "mode" || !options.is_empty() => json!(""),
        None => json!(0),
    }
}

fn nested_edits(saved: &Value, key: &str) -> Vec<Value> {
    [json!(-99), json!(-1), json!(1000), json!(2.5), json!("x")]
        .iter()
        .map(|value| {
            let mut edited = saved.clone();
            set_nested_numbers(&mut edited, key, value);
            edited
        })
        .collect()
}

fn hash_line(text: &mut String, id: &str, label: &str, traces: &[String]) {
    let mut hash = 0xCBF2_9CE4_8422_2325;
    for trace in traces {
        hash = fnv1a(trace.as_bytes(), hash);
        hash = fnv1a(b"\0", hash);
    }
    writeln!(text, "{id} {label}: {:08x}", (hash ^ (hash >> 32)) as u32).unwrap();
}

fn behavior_lines(index: usize, id: &str, text: &mut String) {
    let behavior = get_native_behavior(id).unwrap();
    let seed = index as u64 + 1;
    let saved = played_state(behavior, seed);
    let both = |data: &Value| {
        [false, true].map(|restore| {
            let _loading = Loading { id, restore, data };
            trace(behavior, data.clone(), restore, seed)
        })
    };
    let base: Vec<String> = [Value::Null, json!({}), json!([]), json!("x"), saved.clone()]
        .iter()
        .flat_map(both)
        .collect();
    hash_line(text, id, "base", &base);
    let state = LayerRandom::new(Some(seed)).scope(|| behavior.init(Value::Null).unwrap());
    let menu = behavior.config_menu(&state).unwrap().unwrap_or_default();
    let mut keys: Vec<(String, Vec<String>)> = saved
        .as_object()
        .map(|object| object.keys().map(|key| (key.clone(), Vec::new())).collect())
        .unwrap_or_default();
    for item in menu {
        if item.item_type == BehaviorConfigItemType::Action {
            continue;
        }
        let options = item.options.unwrap_or_default();
        match keys.iter_mut().find(|(key, _)| *key == item.key) {
            Some((_, known)) => *known = options,
            None => keys.push((item.key, options)),
        }
    }
    for key in behavior.action_setting_keys().iter().chain(&UNSAVED_KEYS) {
        if !keys.iter().any(|(known, _)| known == key) {
            keys.push(((*key).to_string(), Vec::new()));
        }
    }
    keys.sort();
    for (key, options) in &keys {
        let reference = reference_value(&saved, key, options);
        let (right_kind, wrong_kind): (Vec<Value>, Vec<Value>) =
            edits(&saved, key, options).into_iter().partition(|edited| {
                let value = &edited[key.as_str()];
                value.is_null() || same_kind(value, &reference)
            });
        let traces: Vec<String> = right_kind.iter().flat_map(both).collect();
        hash_line(text, id, key, &traces);
        let traces: Vec<String> = wrong_kind.iter().flat_map(both).collect();
        hash_line(text, id, &format!("{key} wrong kind"), &traces);
    }
    let mut nested = Vec::new();
    if let Some(object) = saved.as_object() {
        for field in object.values().filter(|field| field.is_array()) {
            numeric_keys(field, &mut nested);
        }
    }
    nested.sort();
    nested.dedup();
    for key in nested {
        let traces: Vec<String> = nested_edits(&saved, &key).iter().flat_map(both).collect();
        hash_line(text, id, &format!("[].{key}"), &traces);
    }
}

fn golden_text() -> String {
    let mut text = String::new();
    for (index, id) in list_native_behavior_ids().iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        behavior_lines(index, id, &mut text);
    }
    text
}

#[test]
fn every_behavior_loads_hand_edited_saves_as_recorded() {
    let actual = golden_text();
    let golden = GOLDEN.replace("\r\n", "\n");
    let differing: Vec<_> = golden
        .lines()
        .zip(actual.lines())
        .filter(|(expected, actual)| expected != actual)
        .map(|(_, actual)| actual)
        .collect();
    assert!(
        differing.is_empty() && golden.lines().count() == actual.lines().count(),
        "differing lines: {differing:#?}
whole actual golden.txt:
{actual}"
    );
}
