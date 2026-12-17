use super::*;
use std::collections::BTreeMap;

pub(super) fn value_i32_at(value: &Value, path: &[&str], fallback: i32) -> i32 {
    let mut current = value;
    for key in path {
        let Some(next) = current.get(*key) else {
            return fallback;
        };
        current = next;
    }
    current.as_i64().unwrap_or(i64::from(fallback)) as i32
}

pub(super) fn value_string_at(value: &Value, path: &[&str], fallback: &str) -> String {
    let mut current = value;
    for key in path {
        let Some(next) = current.get(*key) else {
            return fallback.into();
        };
        current = next;
    }
    current.as_str().unwrap_or(fallback).into()
}

pub(super) fn set_json_path_string(value: &mut Value, path: &[&str], text: &str) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut current = value;
    for key in parents {
        let Some(object) = current.as_object_mut() else {
            return;
        };
        let Some(next) = object.get_mut(*key) else {
            return;
        };
        current = next;
    }
    if let Some(object) = current.as_object_mut() {
        object.insert((*last).to_string(), json!(text));
    }
}

pub(super) fn set_json_path_number(value: &mut Value, path: &[&str], number: f64) {
    let Some((last, parents)) = path.split_last() else {
        return;
    };
    let mut current = value;
    for key in parents {
        let Some(object) = current.as_object_mut() else {
            return;
        };
        let Some(next) = object.get_mut(*key) else {
            return;
        };
        current = next;
    }
    if let Some(object) = current.as_object_mut() {
        object.insert((*last).to_string(), json!(number.round() as i64));
    }
}

/// Visits every object `path` leads to from `value`, where a `*` step enters each array item.
pub(super) fn for_each_object(
    value: &mut Value,
    path: &[&str],
    visit: &mut dyn FnMut(&mut serde_json::Map<String, Value>),
) {
    for_each_value(value, path, &mut |value| {
        if let Some(object) = value.as_object_mut() {
            visit(object);
        }
    });
}

/// Visits every value `path` leads to from `value`, where a `*` step enters each array item.
pub(super) fn for_each_value(value: &mut Value, path: &[&str], visit: &mut dyn FnMut(&mut Value)) {
    match path.split_first() {
        None => visit(value),
        Some((&"*", rest)) => {
            for item in value.as_array_mut().into_iter().flatten() {
                for_each_value(item, rest, visit);
            }
        }
        Some((step, rest)) => {
            if let Some(child) = value.get_mut(*step) {
                for_each_value(child, rest, visit);
            }
        }
    }
}

pub(super) fn set_json_leaf(target: &mut Value, path: &str, value: Value) -> Option<bool> {
    let object = target.as_object_mut()?;
    let changed = object.get(path) != Some(&value);
    if changed {
        object.insert(path.to_string(), value);
    }
    Some(changed)
}

pub(super) fn value_object_to_map(value: &Value) -> BTreeMap<String, Value> {
    value
        .as_object()
        .map(|object| {
            object
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        })
        .unwrap_or_default()
}
