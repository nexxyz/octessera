use super::{
    validate_patch_fields, validate_patch_sample_paths, DeviceRuntimeConfigDto, RuntimeConfigDto,
    Value,
};
use serde_json::json;

pub(super) fn portable_patch_projection(payload: &Value) -> Result<Value, String> {
    let runtime = payload
        .get("runtimeConfig")
        .cloned()
        .unwrap_or_else(|| payload.clone());
    let mut patch = json!({
        "kind": "octessera.patch",
        "schemaVersion": 2,
        "runtimeConfig": patch_runtime_config(runtime)?,
    });
    if let Some(mapping_config) = payload.get("mappingConfig") {
        patch["mappingConfig"] = mapping_config.clone();
    }
    Ok(canonicalize_json(patch))
}

#[cfg(test)]
pub(super) fn portable_patch_bytes(payload: &Value) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&portable_patch_payload_for_save(payload)?)
        .map_err(|error| format!("portable patch cannot be serialized: {error}"))
}

pub(super) fn portable_patch_payload_for_save(payload: &Value) -> Result<Value, String> {
    let mut patch = portable_patch_projection(payload)?;
    super::typed_slot_documents::trim_inactive_type_blocks(&mut patch);
    validate_patch_sample_paths(&patch)?;
    Ok(patch)
}

pub(super) fn local_patch_payload_for_save(payload: &Value) -> Result<Value, String> {
    let mut patch = portable_patch_projection(payload)?;
    super::typed_slot_documents::trim_inactive_type_blocks(&mut patch);
    validate_patch_fields(&patch, &patch)?;
    validate_patch_sample_paths(&patch)?;
    Ok(patch)
}

pub(super) fn device_config_payload_from_payload(payload: Value) -> Result<Value, String> {
    let runtime = payload.get("runtimeConfig").cloned().unwrap_or(payload);
    Ok(json!({ "runtimeConfig": device_runtime_config(runtime)? }))
}

pub(super) fn patch_runtime_config(runtime: Value) -> Result<Value, String> {
    RuntimeConfigDto::from_value(&runtime)?.portable_value()
}

pub(super) fn device_runtime_config(runtime: Value) -> Result<Value, String> {
    let typed = RuntimeConfigDto::from_value(&runtime)?;
    DeviceRuntimeConfigDto::from_runtime(&typed).to_value()
}

fn canonicalize_json(value: Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.into_iter().map(canonicalize_json).collect()),
        Value::Object(object) => {
            let mut entries = object.into_iter().collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            Value::Object(
                entries
                    .into_iter()
                    .map(|(key, value)| (key, canonicalize_json(value)))
                    .collect(),
            )
        }
        value => value,
    }
}
