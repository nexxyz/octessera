use super::*;
use std::path::PathBuf;

/// Records accept or reject, with the error text, for every malformed document the corpus derives
/// from the shipped Pi config: an unknown key in every object, and every key missing or of the
/// wrong type. Arrays contribute their first entry. `OCTESSERA_BLESS_LOAD_CHECK_CORPUS=1`
/// rewrites the recorded results.
fn check_corpus(name: &str, document: &Value, load: impl Fn(&Value) -> Result<Value, String>) {
    let mut lines = vec![format!("valid|{}", outcome(load(document)))];
    for (pointer, mutation, mutated) in malformed_documents(document) {
        lines.push(format!("{pointer}|{mutation}|{}", outcome(load(&mutated))));
    }
    let actual = lines.join("\n") + "\n";
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/load_check_corpus")
        .join(format!("{name}.txt"));
    if std::env::var_os("OCTESSERA_BLESS_LOAD_CHECK_CORPUS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n");
    let differences = expected
        .lines()
        .zip(actual.lines())
        .filter(|(expected, actual)| expected != actual)
        .map(|(expected, actual)| format!("- {expected}\n+ {actual}"))
        .collect::<Vec<_>>();
    assert!(
        differences.is_empty() && expected.lines().count() == actual.lines().count(),
        "{name}: {} recorded load results changed:\n{}",
        differences.len(),
        differences.join("\n")
    );
}

fn outcome(result: Result<Value, String>) -> String {
    match result {
        Ok(_) => "accept".into(),
        Err(error) => format!("reject: {error}"),
    }
}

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

fn shipped_documents() -> (Value, SystemPatchDocuments) {
    let full = crate::pi_default_config();
    let documents = split_system_patch_documents(&full).unwrap();
    (full, documents)
}

#[test]
fn system_document_load_results_stay_recorded_on_both_hosts() {
    let (_, documents) = shipped_documents();
    check_corpus("system_compose", &documents.system, |system| {
        compose_system_patch_documents(system, &documents.patch)
    });
    check_corpus("system_compose_local", &documents.system, |system| {
        compose_local_system_patch_documents(system, &documents.patch)
    });
}

#[test]
fn patch_document_load_results_stay_recorded_on_the_desktop() {
    let (_, documents) = shipped_documents();
    check_corpus("patch_compose", &documents.patch, |patch| {
        compose_system_patch_documents(&documents.system, patch)
    });
}

#[test]
fn patch_document_load_results_stay_recorded_on_the_pi() {
    let (_, documents) = shipped_documents();
    check_corpus("patch_compose_local", &documents.patch, |patch| {
        compose_local_system_patch_documents(&documents.system, patch)
    });
}

#[test]
fn preset_and_portable_patch_load_results_stay_recorded() {
    let (full, documents) = shipped_documents();
    check_corpus("patch_prepare", &documents.patch, |patch| {
        super::super::prepare_patch_payload(patch.clone(), &full).map(|prepared| prepared.payload)
    });
}

#[test]
fn full_config_split_results_stay_recorded() {
    let (full, _) = shipped_documents();
    check_corpus("full_split", &full, |full| {
        split_system_patch_documents(full).map(|documents| documents.patch)
    });
}

#[test]
fn full_config_local_split_results_stay_recorded() {
    let (full, _) = shipped_documents();
    check_corpus("full_split_local", &full, |full| {
        split_local_system_patch_documents(full).map(|documents| documents.patch)
    });
}
