//! The patch a load must leave, which the patch-load scenarios compare the device's patch with.
use crate::native_runner::{portable_patch_projection, with_added_keys, without_retired_keys};
use serde_json::{json, Value};

/// The patch a load of `file` must leave: the file itself in the current schema, its pattern
/// layers showing their grid at Play.
pub(super) fn upgraded(file: &Value) -> Value {
    let mut patch =
        portable_patch_projection(&with_added_keys(&without_retired_keys(file))).unwrap();
    crate::native_runner::typed_slot_documents::trim_inactive_type_blocks(&mut patch);
    for bank in ["auxBindings", "shiftAuxBindings"] {
        let bank = patch["runtimeConfig"][bank].as_object_mut();
        for binding in bank.into_iter().flat_map(|bank| bank.values_mut()) {
            if binding["turnKey"].is_null() && binding["pressAction"].is_null() {
                *binding = Value::Null;
            }
        }
    }
    with_pattern_play_grids(patch)
}

/// `patch` as a load leaves it: the load rewinds the transport, so each pattern layer shows the
/// grid its saved settings draw at Play, not the grid it was saved with.
fn with_pattern_play_grids(mut patch: Value) -> Value {
    let layers = patch["runtimeConfig"]["layers"].as_array_mut();
    for build in layers
        .into_iter()
        .flatten()
        .map(|layer| &mut layer["build"])
    {
        let behavior = build["behaviorId"]
            .as_str()
            .and_then(platform_core::get_native_behavior);
        let Some(behavior) = behavior.filter(|behavior| behavior.is_pattern()) else {
            continue;
        };
        let Some(state) = build["savedState"].as_object_mut() else {
            continue;
        };
        let mut settings = state.clone();
        settings.remove("tiles");
        settings.insert("phase".into(), json!(0));
        let drawn = behavior.init(Value::Object(settings)).unwrap();
        state.insert(
            "tiles".into(),
            behavior.serialize(&drawn).unwrap()["tiles"].clone(),
        );
    }
    patch
}
