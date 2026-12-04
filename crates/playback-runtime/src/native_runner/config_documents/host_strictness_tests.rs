use super::*;

/// Every document the shipped Pi config yields with one unknown key, missing key or wrong-typed
/// value in any object (arrays contribute their first entry).
fn malformed_documents(document: &Value) -> Vec<(String, &'static str, Value)> {
    let mut pointers = Vec::new();
    collect_object_pointers(document, String::new(), &mut pointers);
    let mut documents = Vec::new();
    for pointer in pointers {
        let mut unknown = document.clone();
        unknown
            .pointer_mut(&pointer)
            .and_then(Value::as_object_mut)
            .unwrap()
            .insert("corpusUnknownKey".into(), json!(1));
        documents.push((pointer.clone(), "unknown key", unknown));
        let keys = document
            .pointer(&pointer)
            .and_then(Value::as_object)
            .unwrap()
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for key in keys {
            let mut missing = document.clone();
            let object = missing.pointer_mut(&pointer).and_then(Value::as_object_mut);
            object.unwrap().remove(&key);
            documents.push((format!("{pointer}/{key}"), "missing", missing));
            let mut wrong = document.clone();
            let value = wrong.pointer_mut(&format!("{pointer}/{key}")).unwrap();
            *value = wrong_type(value);
            documents.push((format!("{pointer}/{key}"), "wrong type", wrong));
        }
    }
    documents
}

fn collect_object_pointers(value: &Value, pointer: String, pointers: &mut Vec<String>) {
    match value {
        Value::Object(object) => {
            pointers.push(pointer.clone());
            for (key, value) in object {
                collect_object_pointers(value, format!("{pointer}/{key}"), pointers);
            }
        }
        Value::Array(values) => {
            if let Some(first) = values.first() {
                collect_object_pointers(first, format!("{pointer}/0"), pointers);
            }
        }
        _ => {}
    }
}

fn wrong_type(value: &Value) -> Value {
    match value {
        Value::String(_) => json!(7),
        Value::Object(_) => json!([]),
        Value::Array(_) => json!({}),
        _ => json!("corpus"),
    }
}

#[test]
fn the_pi_rejects_every_malformed_document_the_desktop_rejects() {
    let full = crate::pi_default_config();
    let documents = split_system_patch_documents(&full).unwrap();
    for (pointer, mutation, system) in malformed_documents(&documents.system) {
        assert_eq!(
            compose_system_patch_documents(&system, &documents.patch).is_ok(),
            compose_local_system_patch_documents(&system, &documents.patch).is_ok(),
            "system {pointer} {mutation}"
        );
    }
    for (pointer, mutation, patch) in malformed_documents(&documents.patch) {
        if compose_system_patch_documents(&documents.system, &patch).is_err() {
            assert!(
                compose_local_system_patch_documents(&documents.system, &patch).is_err(),
                "patch {pointer} {mutation}"
            );
        }
    }
    for (pointer, mutation, full) in malformed_documents(&full) {
        if split_system_patch_documents(&full).is_err() {
            assert!(
                split_local_system_patch_documents(&full).is_err(),
                "full config {pointer} {mutation}"
            );
        }
    }
}
