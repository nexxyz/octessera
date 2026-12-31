//! Every target and behavior click a released store saved points, once loaded, at a menu row a
//! picker offers today.
use super::super::compose_system_patch_documents;
use super::bound_behavior_actions::select_layer;
use super::*;
use crate::native_menu::{NativeMenuAction, NativeMenuItem, NativeMenuValue};
use std::collections::BTreeSet;
use std::path::Path;

/// Every target `value` holds, as `(path, key)`: the labeled ones and the keys alone.
fn collect_targets(value: &Value, path: &str, found: &mut Vec<(String, String)>) {
    match value {
        Value::Object(object) => {
            for (name, value) in object {
                let path = format!("{path}/{name}");
                match value {
                    Value::String(key) if matches!(name.as_str(), "turnKey" | "target" | "key") => {
                        found.push((path, key.clone()));
                    }
                    _ => collect_targets(value, &path, found),
                }
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                collect_targets(item, &format!("{path}/{index}"), found);
            }
        }
        _ => {}
    }
}

/// Every behavior click `value` holds, as `(layer, action)`.
fn collect_clicks(value: &Value, found: &mut Vec<(usize, String)>) {
    if value["kind"] == "behavior_action" {
        let action = value["actionType"].as_str().unwrap();
        found.push((value["layer"].as_u64().unwrap() as usize, action.into()));
    }
    let children: Vec<_> = match value {
        Value::Object(object) => object.values().collect(),
        Value::Array(items) => items.iter().collect(),
        _ => Vec::new(),
    };
    for child in children {
        collect_clicks(child, found);
    }
}

/// Every key a picker offers but its Current row, which repeats the saved target, dead or not.
fn collect_offered(item: &NativeMenuItem, offered: &mut BTreeSet<String>) {
    let current = item
        .key
        .as_deref()
        .is_some_and(|key| key.ends_with(".current"));
    if let NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. }) = &item.value
    {
        if !current {
            offered.insert(binding.key.clone());
        }
    }
    for child in &item.children {
        collect_offered(child, offered);
    }
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn every_binding_of_a_released_store_points_at_a_row_that_exists() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/saved_stores");
    let mut dead = Vec::new();
    for version in std::fs::read_dir(&root).unwrap() {
        let version = version.unwrap().path();
        let presets = std::fs::read_dir(version.join("patches"))
            .into_iter()
            .flatten();
        let patches = presets.map(|preset| preset.unwrap().path());
        for path in patches.chain([version.join("default.patch.json")]) {
            let name = path.display();
            let full =
                compose_system_patch_documents(&read(&version.join("system.json")), &read(&path))
                    .unwrap();
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            runner.apply_config_payload(full.clone()).unwrap();
            runner.skip_startup_splash();

            let mut offered = BTreeSet::new();
            collect_offered(&runner.menu.browsable_root(), &mut offered);
            let runtime = &full["runtimeConfig"];
            let mut targets = Vec::new();
            for part in [
                "auxBindings",
                "shiftAuxBindings",
                "faders",
                "linkLfos",
                "midiCcMappings",
                "xy",
            ] {
                collect_targets(&runtime[part], part, &mut targets);
            }
            for (index, layer) in runtime["layers"].as_array().unwrap().iter().enumerate() {
                collect_targets(
                    &layer["paramMods"],
                    &format!("layers/{index}"),
                    &mut targets,
                );
            }
            assert!(!targets.is_empty(), "{name}");
            for (at, key) in targets {
                if !offered.contains(&key) {
                    dead.push(format!("{name} {at}: {key}"));
                }
            }

            let mut clicks = Vec::new();
            collect_clicks(runtime, &mut clicks);
            assert!(!clicks.is_empty(), "{name}");
            for (layer, action) in clicks {
                select_layer(&mut runner, layer);
                if !runner
                    .menu
                    .focus_item_key(&format!("aux1.click.behavior.{action}"))
                {
                    dead.push(format!("{name}: L{} {action}", layer + 1));
                }
            }
        }
    }
    assert!(dead.is_empty(), "{dead:#?}");
}
