use serde_json::{Map, Value};

#[cfg(test)]
pub(super) const SYSTEM_DOCUMENTS: &[&str] = &[
    super::config_documents::SYSTEM_DOCUMENT_KIND,
    super::CONFIG_KIND,
];
#[cfg(test)]
pub(super) const PATCH_DOCUMENTS: &[&str] = &[super::PATCH_KIND, super::CONFIG_KIND];

struct AddedKey {
    kinds: &'static [&'static str],
    path: &'static [&'static str],
    default: fn() -> Value,
}

const ADDED_RUNTIME_KEYS: &[AddedKey] = &[];

/// Loading fills each runtime key in `ADDED_RUNTIME_KEYS` with its default when a document of
/// one of its kinds was saved before the key existed, so an update carries old settings over;
/// a `*` step stands for every item of an array. Removing, renaming, or re-ranging a saved key
/// still means normalizing the existing stores, unless the key only needs dropping
/// (`retired_config_keys`).
pub(crate) fn with_added_keys(document: &Value) -> Value {
    with_runtime_keys(document, ADDED_RUNTIME_KEYS)
}

pub(super) fn is_kind(document: &Value, kinds: &[&str]) -> bool {
    document
        .get("kind")
        .and_then(Value::as_str)
        .is_some_and(|kind| kinds.contains(&kind))
}

fn with_runtime_keys(document: &Value, keys: &[AddedKey]) -> Value {
    let mut upgraded = document.clone();
    for key in keys.iter().filter(|key| is_kind(document, key.kinds)) {
        let Some((name, parents)) = key.path.split_last() else {
            continue;
        };
        if let Some(runtime) = upgraded.get_mut("runtimeConfig") {
            for_each_object(runtime, parents, &mut |object| {
                object.entry(name.to_string()).or_insert_with(key.default);
            });
        }
    }
    upgraded
}

/// Visits every object `path` leads to from `value`, where a `*` step enters each array item.
pub(super) fn for_each_object(
    value: &mut Value,
    path: &[&str],
    visit: &mut dyn FnMut(&mut Map<String, Value>),
) {
    match path.split_first() {
        None => {
            if let Some(object) = value.as_object_mut() {
                visit(object);
            }
        }
        Some((&"*", rest)) => {
            for item in value.as_array_mut().into_iter().flatten() {
                for_each_object(item, rest, visit);
            }
        }
        Some((step, rest)) => {
            if let Some(child) = value.get_mut(*step) {
                for_each_object(child, rest, visit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{compose_local_system_patch_documents, split_system_patch_documents};
    use super::{
        with_runtime_keys, AddedKey, ADDED_RUNTIME_KEYS, PATCH_DOCUMENTS, SYSTEM_DOCUMENTS,
    };
    use serde_json::{json, Value};

    /// The value at `path`, reading a `*` step at the first array item that has the rest.
    fn value_at<'a>(document: &'a Value, path: &[&str]) -> Option<&'a Value> {
        fn step<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
            match path.split_first() {
                None => Some(value),
                Some((&"*", rest)) => value.as_array()?.iter().find_map(|item| step(item, rest)),
                Some((key, rest)) => step(value.get(*key)?, rest),
            }
        }
        step(&document["runtimeConfig"], path)
    }

    #[test]
    fn every_added_key_defaults_to_the_shipped_value() {
        for full in [crate::pi_default_config(), crate::desktop_default_config()] {
            for key in ADDED_RUNTIME_KEYS {
                assert_eq!(value_at(&full, key.path), Some(&(key.default)()));
            }
        }
    }

    #[test]
    fn a_document_saved_before_an_added_key_loads_with_its_default() {
        let full: Value = crate::pi_default_config();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_system = documents.system.clone();
        old_system["runtimeConfig"]["midi"]
            .as_object_mut()
            .unwrap()
            .remove("notesIn");
        let mut old_patch = documents.patch.clone();
        for layer in old_patch["runtimeConfig"]["layers"].as_array_mut().unwrap() {
            layer["link"].as_object_mut().unwrap().remove("scanLanes");
        }
        let keys = [
            AddedKey {
                kinds: SYSTEM_DOCUMENTS,
                path: &["midi", "notesIn"],
                default: || Value::Bool(true),
            },
            AddedKey {
                kinds: PATCH_DOCUMENTS,
                path: &["layers", "*", "link", "scanLanes"],
                default: || Value::String("poly".into()),
            },
        ];

        assert!(compose_local_system_patch_documents(&old_system, &documents.patch).is_err());
        let system = with_runtime_keys(&old_system, &keys);
        let patch = with_runtime_keys(&old_patch, &keys);
        assert_eq!(system, documents.system);
        assert_eq!(patch, documents.patch);
        assert!(compose_local_system_patch_documents(&system, &patch).is_ok());
    }

    #[test]
    fn an_added_key_keeps_a_saved_value_and_stays_in_its_own_document() {
        let keys = [
            AddedKey {
                kinds: SYSTEM_DOCUMENTS,
                path: &["midi", "notesIn"],
                default: || Value::Bool(true),
            },
            AddedKey {
                kinds: PATCH_DOCUMENTS,
                path: &["patchOnly"],
                default: || json!(1),
            },
        ];
        let system = json!({
            "kind": "octessera.system",
            "runtimeConfig": { "midi": { "notesIn": false } }
        });
        assert_eq!(with_runtime_keys(&system, &keys), system);
        let patch = json!({ "kind": "octessera.patch", "runtimeConfig": {} });
        assert_eq!(
            with_runtime_keys(&patch, &keys),
            json!({ "kind": "octessera.patch", "runtimeConfig": { "patchOnly": 1 } })
        );
    }
}
