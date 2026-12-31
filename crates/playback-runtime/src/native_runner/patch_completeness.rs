//! A patch must hold every key a fresh patch holds: loading one that leaves a key out would take
//! a default nobody saved.

use super::{
    native_factory_payload, portable_patch_projection, NativeRunner, NativeRunnerConfig, Value,
};
use serde_json::Map;

/// Where a patch holds bus and Global FX slots, whose members past `type` are each FX type's
/// params, which the config schema validates.
const FX_SLOTS: &[&str] = &["slot1", "slot2", "slot3", "slots"];

/// Objects whose shape depends on their kind (an action, a binding), which the config schema
/// validates; only their presence is checked here.
const KIND_SHAPED: &[&str] = &[
    "action",
    "shiftAction",
    "pressAction",
    "target",
    "shiftTarget",
];

/// Refuses a patch that leaves out a key the fresh template holds, which holds every type block
/// in full: a patch's unused type blocks are filled from their defaults before this check. Every
/// item of an array must hold what the template's item holds; an array a fresh patch keeps empty
/// (Play FX stamps, Fader tiles, sample and drum assignments) takes its item from the shipped
/// factory config.
/// Exempt: a layer's behavior-owned Build data, an FX slot's params, Play FX's `params`, and the Step
/// Rate of a layer without a behavior.
pub(super) fn require_complete_patch(patch: &Value) -> Result<(), String> {
    match first_missing_key(fresh_template()?, patch, "") {
        Some(path) => Err(format!("the patch leaves out {path}")),
        None => Ok(()),
    }
}

/// The patch of a fresh runner, made once.
pub(super) fn fresh_template() -> Result<&'static Value, String> {
    static TEMPLATE: std::sync::OnceLock<Result<Value, String>> = std::sync::OnceLock::new();
    TEMPLATE
        .get_or_init(|| {
            let mut template = portable_patch_projection(
                &NativeRunner::new_without_system_baseline(NativeRunnerConfig::default())?
                    .capture_config_snapshot()
                    .into_payload(),
            )?;
            fill_empty_arrays(
                &mut template,
                &portable_patch_projection(&native_factory_payload())?,
            );
            Ok(template)
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Gives each array `template` keeps empty an item holding the keys every item `factory` holds
/// there has, so a key an item may leave out is never required.
fn fill_empty_arrays(template: &mut Value, factory: &Value) {
    match (template, factory) {
        (Value::Object(template), Value::Object(factory)) => {
            for (key, value) in template.iter_mut() {
                if let Some(factory) = factory.get(key) {
                    fill_empty_arrays(value, factory);
                }
            }
        }
        (Value::Array(template), Value::Array(factory)) => match template.first_mut() {
            None => template.extend(factory.first().cloned().map(|mut common| {
                factory
                    .iter()
                    .for_each(|item| keep_common_keys(&mut common, item));
                common
            })),
            Some(item) => factory
                .iter()
                .for_each(|factory| fill_empty_arrays(item, factory)),
        },
        _ => {}
    }
}

/// Keeps in `common` only the keys `item` holds too, at every depth of objects.
fn keep_common_keys(common: &mut Value, item: &Value) {
    if let (Value::Object(common), Value::Object(item)) = (common, item) {
        common.retain(|key, _| item.contains_key(key));
        for (key, value) in common.iter_mut() {
            keep_common_keys(value, &item[key.as_str()]);
        }
    }
}

/// Whether `patch`, an object under the key `parent`, may leave out `key`.
fn exempt(key: &str, parent: &str, patch: &Map<String, Value>) -> bool {
    match key {
        _ if KIND_SHAPED.contains(&parent) => true,
        "params" => patch.contains_key("fxType"),
        _ if FX_SLOTS.contains(&parent) => key != "type",
        _ if parent == "selected" => key != "fxType" && key != "targetKey",
        "stepRate" => parent == "build" && patch.get("behaviorId") == Some(&"none".into()),
        _ => {
            parent == "build"
                && (key == "savedState" || super::behavior_settings::is_behavior_block(key))
        }
    }
}

/// The path of the first key `template` holds and `patch` leaves out, built only once found.
fn first_missing_key(template: &Value, patch: &Value, parent: &str) -> Option<String> {
    let under = |step: String, rest: String| {
        if rest.starts_with('[') {
            format!("{step}{rest}")
        } else {
            format!("{step}.{rest}")
        }
    };
    match (template, patch) {
        (Value::Object(template), Value::Object(patch)) => template
            .iter()
            .filter(|(key, _)| !exempt(key, parent, patch))
            .find_map(|(key, template)| match patch.get(key) {
                None => Some(key.clone()),
                Some(patch) => {
                    first_missing_key(template, patch, key).map(|rest| under(key.clone(), rest))
                }
            }),
        (Value::Array(template), Value::Array(patch)) => template.first().and_then(|template| {
            patch.iter().enumerate().find_map(|(index, patch)| {
                first_missing_key(template, patch, parent)
                    .map(|rest| under(format!("[{index}]"), rest))
            })
        }),
        _ => None,
    }
}
