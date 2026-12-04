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
            .insert("unknownTestKey".into(), json!(1));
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
        _ => json!("wrong"),
    }
}

/// Runs every malformed form of `base` through the desktop and the Pi load, checks each with
/// `compare`, and returns the case count and the desktop rejections.
fn check_malformed(
    base: &Value,
    desktop: impl Fn(&Value) -> Result<Value, String>,
    pi: impl Fn(&Value) -> Result<Value, String>,
    compare: impl Fn(bool, bool) -> bool,
) -> (usize, usize) {
    assert!(desktop(base).is_ok() && pi(base).is_ok());
    let mut rejected = 0;
    let cases = malformed_documents(base);
    for (pointer, mutation, document) in &cases {
        let desktop_ok = desktop(document).is_ok();
        rejected += usize::from(!desktop_ok);
        assert!(
            compare(desktop_ok, pi(document).is_ok()),
            "{pointer} {mutation}"
        );
    }
    (cases.len(), rejected)
}

#[test]
fn the_pi_rejects_every_malformed_document_the_desktop_rejects() {
    let full = crate::pi_default_config();
    let documents = split_system_patch_documents(&full).unwrap();
    let (cases, rejected) = check_malformed(
        &documents.system,
        |system| compose_system_patch_documents(system, &documents.patch),
        |system| compose_local_system_patch_documents(system, &documents.patch),
        |desktop, pi| desktop == pi,
    );
    assert!(cases >= 100 && rejected >= 100, "system {cases} {rejected}");
    let (cases, rejected) = check_malformed(
        &documents.patch,
        |patch| compose_system_patch_documents(&documents.system, patch),
        |patch| compose_local_system_patch_documents(&documents.system, patch),
        |desktop, pi| desktop || !pi,
    );
    assert!(cases >= 1000 && rejected >= 600, "patch {cases} {rejected}");
    let (cases, rejected) = check_malformed(
        &full,
        |full| split_system_patch_documents(full).map(|documents| documents.patch),
        |full| split_local_system_patch_documents(full).map(|documents| documents.patch),
        |desktop, pi| desktop || !pi,
    );
    assert!(
        cases >= 900 && rejected >= 600,
        "full config {cases} {rejected}"
    );
}
