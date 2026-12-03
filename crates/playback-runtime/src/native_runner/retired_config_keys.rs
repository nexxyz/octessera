use super::added_config_keys::{for_each_object, is_kind};
use serde_json::Value;

type RetiredKey = (
    &'static [&'static str],
    &'static [&'static str],
    fn(&Value) -> bool,
);

const RETIRED_RUNTIME_KEYS: &[RetiredKey] = &[];

/// Loading drops each runtime key in `RETIRED_RUNTIME_KEYS` from documents of the listed kinds
/// when its saved value passes the entry's check (a `*` step stands for every array item). Use an
/// entry only for a value that can go; anything a save still needs means normalizing the existing
/// stores.
pub(crate) fn without_retired_keys(document: &Value) -> Value {
    without_runtime_keys(document, RETIRED_RUNTIME_KEYS)
}

fn without_runtime_keys(document: &Value, keys: &[RetiredKey]) -> Value {
    let mut cleaned = document.clone();
    if let Some(runtime) = cleaned.get_mut("runtimeConfig") {
        for (_, path, retire) in keys.iter().filter(|(kinds, ..)| is_kind(document, kinds)) {
            let Some((key, parents)) = path.split_last() else {
                continue;
            };
            for_each_object(runtime, parents, &mut |parent| {
                if parent.get(*key).is_some_and(retire) {
                    parent.remove(*key);
                }
            });
        }
    }
    cleaned
}

#[cfg(test)]
mod tests {
    use super::super::added_config_keys::{PATCH_DOCUMENTS, SYSTEM_DOCUMENTS};
    use super::super::{compose_local_system_patch_documents, split_system_patch_documents};
    use super::{without_runtime_keys, RetiredKey};
    use serde_json::{json, Value};

    #[test]
    fn a_retired_runtime_key_is_dropped_before_the_strict_checks() {
        let full: Value = crate::pi_default_config();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_system = documents.system.clone();
        old_system["runtimeConfig"]["retiredTestKey"] = json!(true);

        assert!(compose_local_system_patch_documents(&old_system, &documents.patch).is_err());
        let keys: [RetiredKey; 1] = [(SYSTEM_DOCUMENTS, &["retiredTestKey"], |_| true)];
        let cleaned = without_runtime_keys(&old_system, &keys);
        assert_eq!(cleaned, documents.system);
        assert!(compose_local_system_patch_documents(&cleaned, &documents.patch).is_ok());
        assert_eq!(
            without_runtime_keys(&documents.patch, &keys),
            documents.patch
        );
    }

    #[test]
    fn a_retired_key_goes_from_every_array_item_only_when_its_check_passes() {
        let keys: [RetiredKey; 1] = [(
            PATCH_DOCUMENTS,
            &["layers", "*", "link", "retiredTestKey"],
            Value::is_null,
        )];
        let patch = json!({
            "kind": "octessera.patch",
            "runtimeConfig": { "layers": [
                { "link": { "retiredTestKey": null, "kept": 1 } },
                { "link": { "retiredTestKey": 2 } }
            ] }
        });
        assert_eq!(
            without_runtime_keys(&patch, &keys)["runtimeConfig"]["layers"],
            json!([{ "link": { "kept": 1 } }, { "link": { "retiredTestKey": 2 } }])
        );
    }
}
