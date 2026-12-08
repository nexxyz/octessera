use super::config_document_presence::require_full_runtime_presence;
use super::{
    validate_audio_outputs, validate_canonical_lfo_bank_shape, validate_config_payload,
    with_added_keys, without_retired_keys, ConfigDto, Value, INSTRUMENT_COUNT,
};

mod missing_field_defaults;

use missing_field_defaults::default_missing_instrument_blocks_in_full_config;

pub(super) const CONFIG_KIND: &str = "octessera.config";
pub(super) const PATCH_KIND: &str = "octessera.patch";
pub(super) const CONFIG_SCHEMA_VERSION: u64 = 2;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct PreparedConfigPayload {
    pub(super) payload: Value,
    pub(super) envelope: ConfigDto,
    pub(super) source_revision: Option<u64>,
}

pub(super) fn prepare_config_payload(
    input: Value,
    current: &Value,
) -> Result<PreparedConfigPayload, String> {
    let input = with_added_keys(&without_retired_keys(&input));
    let (mut input, source_revision) = parse_envelope(input, CONFIG_KIND)?;
    validate_canonical_lfo_bank_shape(&input)?;
    if !has_global_lfo_bank(&input) {
        return Err("runtimeConfig.linkLfos must be supplied in a v2 full config".into());
    }
    validate_supplied_audio_outputs(&input)?;
    default_missing_instrument_blocks_in_full_config(&mut input);
    super::drum_config::normalize_complete_voice_bank(&mut input);
    require_full_runtime_presence(&input["runtimeConfig"], "full config.runtimeConfig")?;
    let mut payload = input;
    set_config_envelope(
        &mut payload,
        source_revision.or_else(|| revision_of(current)),
    );
    validate_config_payload(&payload)?;
    super::patch_completeness::require_complete_patch(&super::portable_patch_projection(
        &payload,
    )?)?;
    let envelope = ConfigDto::decode(&payload)?;
    Ok(PreparedConfigPayload {
        payload,
        envelope,
        source_revision,
    })
}

/// The patch document of a complete full config.
pub(super) fn patch_document_from_full_config(full_config: Value) -> Result<Value, String> {
    super::portable_patch_payload_for_save(
        &prepare_config_payload(full_config, &Value::Null)?.payload,
    )
}

/// Accepts only a `kind` and `schemaVersion` envelope of the current schema; every saved
/// document has carried one, so a payload without it is not a document.
fn parse_envelope(input: Value, expected_kind: &str) -> Result<(Value, Option<u64>), String> {
    let object = input
        .as_object()
        .ok_or_else(|| "configuration payload must be an object".to_string())?;
    if !object.contains_key("kind") || !object.contains_key("schemaVersion") {
        return Err("configuration envelope must include kind and schemaVersion".into());
    }
    let kind = object
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| "configuration envelope kind must be a string".to_string())?;
    if kind != expected_kind {
        return Err(format!("unsupported configuration envelope kind `{kind}`"));
    }
    let version = object
        .get("schemaVersion")
        .and_then(Value::as_u64)
        .ok_or_else(|| "configuration schemaVersion must be an integer".to_string())?;
    if version != CONFIG_SCHEMA_VERSION {
        return Err(format!(
            "unsupported configuration schema version {version}"
        ));
    }
    let revision = object
        .get("revision")
        .map(|value| {
            value
                .as_u64()
                .ok_or_else(|| "configuration revision must be an unsigned integer".to_string())
        })
        .transpose()?;
    if let Some(runtime) = object.get("runtimeConfig") {
        if !runtime.is_object() {
            return Err("runtimeConfig must be an object".into());
        }
    }
    Ok((input, revision))
}

fn has_global_lfo_bank(payload: &Value) -> bool {
    payload
        .get("runtimeConfig")
        .unwrap_or(payload)
        .get("linkLfos")
        .is_some()
}

fn set_config_envelope(payload: &mut Value, revision: Option<u64>) {
    let Some(object) = payload.as_object_mut() else {
        return;
    };
    object.insert("kind".into(), Value::String(CONFIG_KIND.into()));
    object.insert(
        "schemaVersion".into(),
        Value::Number(CONFIG_SCHEMA_VERSION.into()),
    );
    if let Some(revision) = revision {
        object.insert("revision".into(), Value::Number(revision.into()));
    }
}

fn revision_of(payload: &Value) -> Option<u64> {
    payload.get("revision").and_then(Value::as_u64)
}

fn validate_supplied_audio_outputs(payload: &Value) -> Result<(), String> {
    let runtime = payload.get("runtimeConfig").unwrap_or(payload);
    let Some(runtime) = runtime.as_object() else {
        return Ok(());
    };
    validate_audio_outputs(runtime)
}
