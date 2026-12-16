//! Complete config and patch documents a test builds by writing an overlay over the runner's
//! own: a load itself never merges.

use super::*;

/// The runner's whole config with `overlay` merged over it, as one complete versioned payload.
/// A layer the overlay gives another behavior keeps no saved state of the old one, and that
/// behavior reads its settings from its world unless the overlay gives them.
pub(crate) fn config_with(runner: &NativeRunner, overlay: Value) -> Value {
    let mut payload = merge_values(&runner.config_payload(), &overlay);
    let layers = overlay["runtimeConfig"]["layers"].as_array().cloned();
    for (index, layer) in layers.into_iter().flatten().enumerate() {
        let build = &layer["build"];
        let Some(behavior_id) = build.get("behaviorId").and_then(Value::as_str) else {
            continue;
        };
        let saved = payload["runtimeConfig"]["layers"][index]["build"]
            .as_object_mut()
            .unwrap();
        if build.get("savedState").is_none() {
            saved.remove("savedState");
        }
        if behavior_id != "none" && build.get(behavior_id).is_none() {
            saved.insert(behavior_id.into(), json!({}));
        }
    }
    payload
}

/// The runner's own patch with `overlay` written over it, as the complete patch document a
/// load takes.
pub(crate) fn patch_with(runner: &NativeRunner, overlay: Value) -> Value {
    portable_patch_projection(&config_with(runner, overlay)).unwrap()
}

/// `overlay` written over `base`: objects key by key, arrays index by index. Tests only: a
/// patch load never merges.
fn merge_values(base: &Value, overlay: &Value) -> Value {
    match (base, overlay) {
        (Value::Object(base), Value::Object(overlay)) => {
            let mut merged = base.clone();
            for (key, value) in overlay {
                let next = merged
                    .get(key)
                    .map(|current| merge_values(current, value))
                    .unwrap_or_else(|| value.clone());
                merged.insert(key.clone(), next);
            }
            Value::Object(merged)
        }
        (Value::Array(base), Value::Array(overlay)) => {
            let mut merged = base.clone();
            for (index, value) in overlay.iter().enumerate() {
                match merged.get(index) {
                    Some(current) => merged[index] = merge_values(current, value),
                    None => merged.push(value.clone()),
                }
            }
            Value::Array(merged)
        }
        (_, overlay) => overlay.clone(),
    }
}
