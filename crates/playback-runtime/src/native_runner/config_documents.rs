use super::config_document_presence::{
    require_aux_banks, require_full_runtime_presence, require_patch_instrument_blocks,
};
use super::{
    device_config_payload_from_payload, local_patch_payload_for_save, portable_patch_projection,
    prepare_config_payload, validate_config_payload, validate_patch_fields,
    validate_patch_sample_paths, with_added_keys, without_retired_keys, ConfigDto, Value,
    CONFIG_KIND, CONFIG_SCHEMA_VERSION, GRID_HEIGHT, GRID_WIDTH, PATCH_KIND,
};
use serde_json::json;

pub(super) const SYSTEM_DOCUMENT_KIND: &str = "octessera.system";
const SYSTEM_DOCUMENT_VERSION: u64 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct SystemPatchDocuments {
    pub system: Value,
    pub patch: Value,
}

/// The one split of a full config into its System and patch documents, the inverse of
/// `compose_system_patch_documents`.
pub fn split_system_patch_documents(full_config: &Value) -> Result<SystemPatchDocuments, String> {
    let normalized = normalize_full_config(full_config)?;
    let patch = local_patch_payload_for_save(&normalized)?;
    require_local_patch_fixed_arrays(&patch["runtimeConfig"])?;
    split_normalized_documents(&normalized, patch)
}

fn split_normalized_documents(
    normalized: &Value,
    patch: Value,
) -> Result<SystemPatchDocuments, String> {
    let system = system_document(normalized)?;
    Ok(SystemPatchDocuments { system, patch })
}

/// The System document of a full config that is already valid, such as the runner's own.
pub(super) fn system_document(full_config: &Value) -> Result<Value, String> {
    let device = device_config_payload_from_payload(full_config.clone())?;
    Ok(json!({
        "kind": SYSTEM_DOCUMENT_KIND,
        "schemaVersion": SYSTEM_DOCUMENT_VERSION,
        "runtimeConfig": device["runtimeConfig"],
    }))
}

pub fn saved_patch_header(patch: &Value) -> Value {
    json!({ "kind": patch["kind"], "schemaVersion": patch["schemaVersion"] })
}

/// The one composition of a System document and a patch document: every patch load, and every
/// host check that admits a patch, goes through it.
pub fn compose_system_patch_documents(system: &Value, patch: &Value) -> Result<Value, String> {
    let full = compose_system_patch_documents_structure(system, patch)?;
    validate_patch_sample_paths(patch)?;
    Ok(full)
}

fn require_local_patch_fixed_arrays(runtime: &Value) -> Result<(), String> {
    let layers = require_fixed_array(
        runtime.get("layers"),
        "patch.runtimeConfig.layers",
        platform_core::LAYER_COUNT,
    )?;
    let instruments = require_fixed_array(
        runtime.get("instruments"),
        "patch.runtimeConfig.instruments",
        platform_core::INSTRUMENT_COUNT,
    )?;

    for (index, instrument) in instruments.iter().enumerate() {
        require_patch_instrument_blocks(
            instrument,
            &format!("patch.runtimeConfig.instruments[{index}]"),
        )?;
        let sample = instrument
            .get("sample")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                format!("patch.runtimeConfig.instruments[{index}].sample is required")
            })?;
        require_fixed_array(
            sample.get("slots"),
            &format!("patch.runtimeConfig.instruments[{index}].sample.slots"),
            platform_core::SAMPLE_SLOT_COUNT,
        )?;
    }

    let mixer = runtime
        .get("mixer")
        .and_then(Value::as_object)
        .ok_or_else(|| "patch.runtimeConfig.mixer is required".to_string())?;
    require_fixed_array(
        mixer.get("buses"),
        "patch.runtimeConfig.mixer.buses",
        platform_core::BUS_COUNT,
    )?;
    let master = mixer
        .get("master")
        .and_then(Value::as_object)
        .ok_or_else(|| "patch.runtimeConfig.mixer.master is required".to_string())?;
    require_fixed_array(
        master.get("slots"),
        "patch.runtimeConfig.mixer.master.slots",
        platform_core::GLOBAL_FX_SLOT_COUNT,
    )?;

    for (index, layer) in layers.iter().enumerate() {
        let link = layer
            .get("link")
            .and_then(Value::as_object)
            .ok_or_else(|| format!("patch.runtimeConfig.layers[{index}].link is required"))?;
        require_fixed_array(
            link.get("triggerProbabilityMap"),
            &format!("patch.runtimeConfig.layers[{index}].link.triggerProbabilityMap"),
            GRID_WIDTH * GRID_HEIGHT,
        )?;
    }
    Ok(())
}

fn require_fixed_array<'a>(
    value: Option<&'a Value>,
    path: &str,
    expected_len: usize,
) -> Result<&'a [Value], String> {
    let values = value
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{path} must contain exactly {expected_len} entries"))?;
    if values.len() != expected_len {
        return Err(format!(
            "{path} must contain exactly {expected_len} entries"
        ));
    }
    Ok(values)
}

fn compose_system_patch_documents_structure(
    system: &Value,
    patch: &Value,
) -> Result<Value, String> {
    let system = &with_added_keys(&without_retired_keys(system));
    let patch = &with_added_keys(&without_retired_keys(patch));
    let system_runtime =
        document_runtime(system, SYSTEM_DOCUMENT_KIND, SYSTEM_DOCUMENT_VERSION, false)?;
    let patch_runtime = document_runtime(patch, PATCH_KIND, CONFIG_SCHEMA_VERSION, true)?;
    require_local_patch_fixed_arrays(patch_runtime)?;
    require_aux_banks(patch_runtime, "patch.runtimeConfig")?;
    require_mapping_config(patch, "patch document")?;

    let runtime_config = compose_runtime_config(patch_runtime, system_runtime)?;
    require_full_runtime_presence(&runtime_config, "composed runtimeConfig")?;

    let canonical_patch = portable_patch_projection(patch)?;
    if canonical_patch != *patch {
        return Err(
            "patch has settings this version doesn't know: saved by a newer Octessera, or damaged"
                .into(),
        );
    }
    require_complete_patch(patch)?;
    let projected_system =
        device_config_payload_from_payload(json!({ "runtimeConfig": system_runtime }))?;
    validate_projection_preserves_data(
        system_runtime,
        &projected_system["runtimeConfig"],
        "system.runtimeConfig",
    )?;

    let play_mode = runtime_config
        .get("playMode")
        .and_then(Value::as_str)
        .ok_or_else(|| "patch document is missing runtimeConfig.playMode".to_string())?;
    let mut full = json!({
        "kind": CONFIG_KIND,
        "schemaVersion": CONFIG_SCHEMA_VERSION,
        "runtimeConfig": runtime_config,
        "system": { "playMode": play_mode },
    });
    if let Some(mapping_config) = patch.get("mappingConfig") {
        full["mappingConfig"] = mapping_config.clone();
    }
    validate_config_payload(&full)?;
    validate_patch_fields(&full, &full)?;
    Ok(full)
}

/// Data its owner fills with its own defaults when a patch leaves it out: a behavior's config,
/// history and saved state, an effect's params, and the Step Rate only a layer with a behavior
/// has.
const OWNER_DEFAULTED: &[&str] = &[
    "behaviorConfig",
    "behaviorConfigHistory",
    "savedState",
    "params",
    "stepRate",
];

/// Refuses a patch that leaves out a key a fresh patch holds, outside `OWNER_DEFAULTED` data:
/// loading it would take a default nobody saved. Each item of an array must hold what a fresh
/// item holds.
pub(super) fn require_complete_patch(patch: &Value) -> Result<(), String> {
    static FRESH_PATCH: std::sync::OnceLock<Result<Value, String>> = std::sync::OnceLock::new();
    let fresh = FRESH_PATCH
        .get_or_init(|| {
            super::NativeRunner::new_without_system_baseline(super::NativeRunnerConfig::default())?
                .capture_config_snapshot()
                .into_local_patch_payload()
        })
        .as_ref()
        .map_err(Clone::clone)?;
    match first_missing_key(fresh, patch) {
        Some(path) => Err(format!("the patch leaves out {path}")),
        None => Ok(()),
    }
}

/// The path of the first key `fresh` holds and `patch` leaves out, built only once found.
fn first_missing_key(fresh: &Value, patch: &Value) -> Option<String> {
    let under = |step: String, rest: String| {
        if rest.starts_with('[') {
            format!("{step}{rest}")
        } else {
            format!("{step}.{rest}")
        }
    };
    match (fresh, patch) {
        (Value::Object(fresh), Value::Object(patch)) => fresh
            .iter()
            .filter(|(key, _)| !OWNER_DEFAULTED.contains(&key.as_str()))
            .find_map(|(key, fresh)| match patch.get(key) {
                None => Some(key.clone()),
                Some(patch) => first_missing_key(fresh, patch).map(|rest| under(key.clone(), rest)),
            }),
        (Value::Array(fresh), Value::Array(patch)) => fresh.first().and_then(|fresh| {
            patch.iter().enumerate().find_map(|(index, patch)| {
                first_missing_key(fresh, patch).map(|rest| under(format!("[{index}]"), rest))
            })
        }),
        _ => None,
    }
}

fn normalize_full_config(full_config: &Value) -> Result<Value, String> {
    let full_config = &with_added_keys(&without_retired_keys(full_config));
    let runtime = full_config
        .get("runtimeConfig")
        .ok_or_else(|| "full config is missing runtimeConfig".to_string())?;
    require_full_runtime_presence(runtime, "full config.runtimeConfig")?;
    let config = ConfigDto::decode(full_config)?;
    if !config.extensions().is_empty() {
        return Err("full config contains unknown top-level fields".into());
    }
    validate_config_payload(full_config)?;
    validate_patch_fields(full_config, full_config)?;
    require_mapping_config(full_config, "full config")?;

    let typed_runtime = config.typed_runtime_config_value()?;
    validate_projection_preserves_data(config.runtime_config(), &typed_runtime, "runtimeConfig")?;
    let normalized = prepare_config_payload(full_config.clone(), &Value::Null)?.payload;
    let normalized_runtime = normalized["runtimeConfig"].clone();
    let play_mode = normalized_runtime
        .get("playMode")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "full config is missing runtimeConfig.playMode".to_string())?;
    validate_full_system(config.system(), play_mode.as_str())?;
    let mut normalized = full_config.clone();
    normalized["runtimeConfig"] = normalized_runtime;
    normalized["system"] = json!({ "playMode": play_mode });
    if let Some(object) = normalized.as_object_mut() {
        object.remove("revision");
    }
    validate_config_payload(&normalized)?;
    validate_patch_fields(&normalized, &normalized)?;
    Ok(normalized)
}

fn document_runtime<'a>(
    document: &'a Value,
    expected_kind: &str,
    expected_version: u64,
    allow_mapping_config: bool,
) -> Result<&'a Value, String> {
    let object = document
        .as_object()
        .ok_or_else(|| format!("{expected_kind} document must be an object"))?;
    for key in object.keys() {
        let allowed = matches!(key.as_str(), "kind" | "schemaVersion" | "runtimeConfig")
            || (allow_mapping_config && key == "mappingConfig");
        if !allowed {
            return Err(format!(
                "{expected_kind} document has unsupported field `{key}`"
            ));
        }
    }
    if object.get("kind").and_then(Value::as_str) != Some(expected_kind) {
        return Err(format!("expected document kind `{expected_kind}`"));
    }
    if object.get("schemaVersion").and_then(Value::as_u64) != Some(expected_version) {
        return Err(format!(
            "{expected_kind} document schemaVersion must be {expected_version}"
        ));
    }
    object
        .get("runtimeConfig")
        .filter(|runtime| runtime.is_object())
        .ok_or_else(|| format!("{expected_kind} document is missing runtimeConfig object"))
}

fn require_mapping_config(document: &Value, context: &str) -> Result<(), String> {
    if !document.get("mappingConfig").is_some_and(Value::is_object) {
        return Err(format!("{context} mappingConfig must be an object"));
    }
    Ok(())
}

fn validate_full_system(system: Option<&Value>, runtime_play_mode: &str) -> Result<(), String> {
    let Some(system) = system else {
        return Ok(());
    };
    let object = system
        .as_object()
        .ok_or_else(|| "full config system must be an object".to_string())?;
    if object.keys().any(|key| key != "playMode") {
        return Err("full config system contains unsupported fields".into());
    }
    if let Some(system_play_mode) = object.get("playMode") {
        if system_play_mode.as_str() != Some(runtime_play_mode) {
            return Err("full config system.playMode conflicts with runtimeConfig.playMode".into());
        }
    }
    Ok(())
}

fn validate_projection_preserves_data(
    source: &Value,
    projection: &Value,
    path: &str,
) -> Result<(), String> {
    match (source, projection) {
        (Value::Object(source), Value::Object(projection)) => {
            for (key, value) in source {
                let Some(projected) = projection.get(key) else {
                    return Err(format!(
                        "{path}.{key} is not preserved by the native config DTO"
                    ));
                };
                validate_projection_preserves_data(value, projected, &format!("{path}.{key}"))?;
            }
            for (key, value) in projection {
                if !source.contains_key(key) && !value.is_null() {
                    return Err(format!(
                        "{path}.{key} is defaulted by the native config DTO"
                    ));
                }
            }
        }
        (Value::Array(source), Value::Array(projection)) => {
            if source.len() != projection.len() {
                return Err(format!(
                    "{path} array length changes in the native config DTO"
                ));
            }
            for (index, (value, projected)) in source.iter().zip(projection).enumerate() {
                validate_projection_preserves_data(value, projected, &format!("{path}[{index}]"))?;
            }
        }
        (Value::Number(source), Value::Number(projection))
            if source.as_f64() == projection.as_f64() => {}
        _ if source != projection => {
            return Err(format!("{path} is normalized by the native config DTO"));
        }
        _ => {}
    }
    Ok(())
}

fn compose_runtime_config(patch: &Value, system: &Value) -> Result<Value, String> {
    let mut runtime = patch
        .as_object()
        .ok_or_else(|| "patch runtimeConfig must be an object".to_string())?
        .clone();
    let system = system
        .as_object()
        .ok_or_else(|| "system runtimeConfig must be an object".to_string())?;
    for (key, value) in system {
        match key.as_str() {
            "sound" => {
                let patch_sound = runtime.get(key).unwrap_or(&Value::Null);
                runtime.insert(key.clone(), merge_sound(patch_sound, value)?);
            }
            _ if runtime.contains_key(key) => {
                return Err(format!("a patch can't carry the System setting {key}"));
            }
            _ => {
                runtime.insert(key.clone(), value.clone());
            }
        }
    }
    Ok(Value::Object(runtime))
}

fn merge_sound(patch: &Value, system: &Value) -> Result<Value, String> {
    let mut merged = patch
        .as_object()
        .ok_or_else(|| "patch runtimeConfig.sound must be an object".to_string())?
        .clone();
    let system = system
        .as_object()
        .ok_or_else(|| "system runtimeConfig.sound must be an object".to_string())?;
    for (key, value) in system {
        if merged.contains_key(key) {
            return Err(format!(
                "a patch can't carry the System setting sound.{key}"
            ));
        }
        merged.insert(key.clone(), value.clone());
    }
    Ok(Value::Object(merged))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod host_strictness_tests;
