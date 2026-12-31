use crate::is_valid_preset_name;
use crate::native_runner::{
    apply_user_data_patch_payload, normalize_user_data_patch_payload,
    validate_user_data_config_payload, with_added_keys, without_retired_keys,
};
use crate::{compose_system_patch_documents, split_system_patch_documents};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

mod format;
mod preferences;
mod validation;

pub const USER_DATA_BUNDLE_KIND: &str = "octessera.user-data";
pub const USER_DATA_BUNDLE_SCHEMA_VERSION: u64 = 1;
pub const USER_DATA_MAX_BUNDLE_BYTES: usize = 32 * 1024 * 1024;
pub const USER_DATA_MAX_PRESETS: usize = 256;
pub const USER_DATA_MAX_PRESET_NAME_CHARS: usize = 96;
pub const USER_DATA_MAX_MEDIA_REFERENCES: usize = 256;
/// Metadata, current and default state and preferences, then every preset and media reference.
pub const USER_DATA_MAX_MANIFEST_ENTRIES: usize =
    4 + USER_DATA_MAX_PRESETS + USER_DATA_MAX_MEDIA_REFERENCES;
pub const USER_DATA_MAX_ITEM_BYTES: usize = 512 * 1024;
pub const USER_DATA_MAX_METADATA_CHARS: usize = 96;
pub const USER_DATA_MAX_MEDIA_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const USER_DATA_MAX_TOTAL_MEDIA_BYTES: u64 = 16 * 1024 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserDataBundleMetadata {
    #[serde(rename = "boardProfile")]
    pub board_profile: String,
    #[serde(rename = "runtimeVersion")]
    pub runtime_version: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserDataPreset {
    #[serde(rename = "displayName")]
    pub display_name: String,
    #[serde(serialize_with = "format::key_sorted")]
    pub patch: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserDataMusicalState {
    #[serde(serialize_with = "format::key_sorted")]
    pub patch: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserDataMediaKind {
    Sample,
    Audio,
    Screen,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserDataMediaReference {
    #[serde(rename = "displayName")]
    pub display_name: String,
    pub id: String,
    pub kind: UserDataMediaKind,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserDataManifestEntryKind {
    Metadata,
    Preset,
    CurrentState,
    DefaultState,
    Preferences,
    Media,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserDataManifestEntry {
    pub kind: UserDataManifestEntryKind,
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

/// `preferences::shape` rejects unknown keys; serde's `deny_unknown_fields` would reject every key
/// of a flattened map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserPreferenceDelta {
    #[serde(flatten, serialize_with = "format::key_sorted_entries")]
    pub values: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UserDataArchiveReconstruction {
    pub system: Value,
    pub current_patch: Value,
    pub default_patch: Value,
}

impl UserPreferenceDelta {
    pub fn empty() -> Self {
        Self {
            values: BTreeMap::new(),
        }
    }
}

/// The bundle's fields and those of everything in it stand in the order of their wire names, so
/// its bytes have every object's keys sorted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserDataBundle {
    #[serde(rename = "currentState")]
    pub current_state: UserDataMusicalState,
    #[serde(rename = "defaultState")]
    pub default_state: UserDataMusicalState,
    pub kind: String,
    pub manifest: Vec<UserDataManifestEntry>,
    pub media: Vec<UserDataMediaReference>,
    #[serde(rename = "mediaIncluded")]
    pub media_included: bool,
    pub metadata: UserDataBundleMetadata,
    pub preferences: UserPreferenceDelta,
    pub presets: Vec<UserDataPreset>,
    #[serde(rename = "schemaVersion")]
    pub schema_version: u64,
}

pub fn is_safe_user_data_name(name: &str) -> bool {
    name.chars().count() <= USER_DATA_MAX_PRESET_NAME_CHARS && is_valid_preset_name(name)
}

/// Custom samples may sit in folders, so a sample id is a relative path of safe names.
pub const USER_DATA_MAX_SAMPLE_PATH_PARTS: usize = 4;

pub fn is_safe_user_data_media_id(kind: &UserDataMediaKind, id: &str) -> bool {
    match kind {
        UserDataMediaKind::Sample => {
            let parts = id.split('/').collect::<Vec<_>>();
            parts.len() <= USER_DATA_MAX_SAMPLE_PATH_PARTS
                && parts.iter().all(|part| is_safe_user_data_name(part))
        }
        UserDataMediaKind::Audio | UserDataMediaKind::Screen => is_safe_user_data_name(id),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn new_user_data_bundle(
    metadata: UserDataBundleMetadata,
    mut presets: Vec<UserDataPreset>,
    current_state: UserDataMusicalState,
    default_state: UserDataMusicalState,
    preferences: UserPreferenceDelta,
    media_included: bool,
    mut media: Vec<UserDataMediaReference>,
    canonical_defaults: &Value,
) -> Result<UserDataBundle, String> {
    if presets.len() > USER_DATA_MAX_PRESETS {
        return Err("user-data bundle has too many presets".into());
    }
    if media.len() > USER_DATA_MAX_MEDIA_REFERENCES {
        return Err("user-data bundle has too many media references".into());
    }
    validation::metadata(&metadata)?;
    let current_state = UserDataMusicalState {
        patch: normalize_patch(current_state.patch, canonical_defaults)?,
    };
    let default_state = UserDataMusicalState {
        patch: normalize_patch(default_state.patch, canonical_defaults)?,
    };
    for preset in &mut presets {
        validation::name(&preset.display_name, "preset display name")?;
        preset.patch = normalize_patch(std::mem::take(&mut preset.patch), canonical_defaults)?;
    }
    presets.sort_by(|left, right| left.display_name.cmp(&right.display_name));
    validation::unique_names(presets.iter().map(|preset| preset.display_name.as_str()))?;
    media.sort_by(|left, right| format::media_sort_key(left).cmp(&format::media_sort_key(right)));
    for reference in &media {
        validation::media_reference(reference)?;
    }
    let mut bundle = UserDataBundle {
        kind: USER_DATA_BUNDLE_KIND.into(),
        schema_version: USER_DATA_BUNDLE_SCHEMA_VERSION,
        metadata,
        manifest: Vec::new(),
        presets,
        current_state,
        default_state,
        preferences,
        media_included,
        media,
    };
    validation::structural(&bundle)?;
    bundle.manifest = manifest_for_validated_user_data_bundle(&bundle)?;
    apply_user_preference_delta(canonical_defaults, &bundle.preferences)?;
    Ok(bundle)
}

pub fn manifest_for_user_data_bundle(
    bundle: &UserDataBundle,
) -> Result<Vec<UserDataManifestEntry>, String> {
    validation::structural(bundle)?;
    manifest_for_validated_user_data_bundle(bundle)
}

pub fn validate_user_data_bundle(
    bundle: &UserDataBundle,
    canonical_defaults: &Value,
) -> Result<(), String> {
    validation::structural(bundle)?;
    validate_user_data_bundle_contents(bundle, canonical_defaults)
}

fn validate_user_data_bundle_contents(
    bundle: &UserDataBundle,
    canonical_defaults: &Value,
) -> Result<(), String> {
    validate_user_data_config_payload(canonical_defaults)?;
    if bundle.manifest != manifest_for_validated_user_data_bundle(bundle)? {
        return Err("user-data bundle manifest does not match its contents".into());
    }
    for (path, patch) in [
        ("currentState.patch", &bundle.current_state.patch),
        ("defaultState.patch", &bundle.default_state.patch),
    ] {
        validate_canonical_patch(patch, canonical_defaults, path)?;
    }
    for (index, preset) in bundle.presets.iter().enumerate() {
        validate_canonical_patch(
            &preset.patch,
            canonical_defaults,
            &format!("presets[{index}].patch"),
        )?;
    }
    apply_user_preference_delta(canonical_defaults, &bundle.preferences)?;
    if format::bundle_bytes(bundle)?.len() > USER_DATA_MAX_BUNDLE_BYTES {
        return Err("user-data bundle exceeds its size limit".into());
    }
    Ok(())
}

pub fn encode_user_data_bundle(bundle: &UserDataBundle) -> Result<Vec<u8>, String> {
    let sorted = bundle
        .presets
        .windows(2)
        .all(|pair| pair[0].display_name <= pair[1].display_name)
        && bundle
            .media
            .windows(2)
            .all(|pair| format::media_sort_key(&pair[0]) <= format::media_sort_key(&pair[1]));
    let resorted;
    let canonical_bundle = if sorted {
        bundle
    } else {
        let mut copy = bundle.clone();
        copy.presets
            .sort_by(|left, right| left.display_name.cmp(&right.display_name));
        copy.media.sort_by(|left, right| {
            format::media_sort_key(left).cmp(&format::media_sort_key(right))
        });
        resorted = copy;
        &resorted
    };
    validation::structural(canonical_bundle)?;
    if canonical_bundle.manifest != manifest_for_validated_user_data_bundle(canonical_bundle)? {
        return Err("user-data bundle manifest does not match its contents".into());
    }
    let bytes = format::bundle_bytes(canonical_bundle)?;
    if bytes.len() > USER_DATA_MAX_BUNDLE_BYTES {
        return Err("user-data bundle exceeds its size limit".into());
    }
    Ok(bytes)
}

pub fn decode_user_data_bundle(
    bytes: &[u8],
    canonical_defaults: &Value,
) -> Result<UserDataBundle, String> {
    if bytes.len() > USER_DATA_MAX_BUNDLE_BYTES {
        return Err("user-data bundle exceeds its size limit".into());
    }
    let bundle: UserDataBundle = serde_json::from_slice(bytes)
        .map_err(|error| format!("user-data bundle fields are invalid: {error}"))?;
    if bundle.kind != USER_DATA_BUNDLE_KIND {
        return Err("unsupported user-data bundle kind".into());
    }
    if bundle.schema_version != USER_DATA_BUNDLE_SCHEMA_VERSION {
        return Err(format!(
            "unsupported user-data schema version {}",
            bundle.schema_version
        ));
    }
    validation::manifest_shape(&bundle)?;
    validate_user_data_bundle(&bundle, canonical_defaults)?;
    Ok(bundle)
}

pub fn preference_delta_from_config(
    current: &Value,
    canonical_defaults: &Value,
) -> Result<UserPreferenceDelta, String> {
    validate_user_data_config_payload(current)?;
    validate_user_data_config_payload(canonical_defaults)?;
    let current_runtime = validation::runtime(current, "current")?;
    let default_runtime = validation::runtime(canonical_defaults, "canonical defaults")?;
    let current_values = preferences::projection(current_runtime);
    let defaults = preferences::projection(default_runtime);
    let delta = UserPreferenceDelta {
        values: current_values
            .into_iter()
            .filter(|(key, value)| defaults.get(key) != Some(value))
            .collect(),
    };
    preferences::validate(&delta, canonical_defaults)?;
    Ok(delta)
}

pub fn apply_user_preference_delta(
    canonical_defaults: &Value,
    delta: &UserPreferenceDelta,
) -> Result<Value, String> {
    validate_user_data_config_payload(canonical_defaults)?;
    preferences::validate(delta, canonical_defaults)?;
    preferences::apply(canonical_defaults, delta)
}

pub fn apply_user_data_patch_and_preferences(
    canonical_defaults: &Value,
    patch: &Value,
    preferences: &UserPreferenceDelta,
) -> Result<Value, String> {
    let base = apply_user_preference_delta(canonical_defaults, preferences)?;
    apply_user_data_patch_payload(patch.clone(), &base)
}

pub fn reconstruct_user_data_archive(
    canonical_defaults: &Value,
    target_system: &Value,
    target_patch: &Value,
    archive_current_patch: &Value,
    archive_default_patch: &Value,
    preferences: &UserPreferenceDelta,
) -> Result<UserDataArchiveReconstruction, String> {
    compose_system_patch_documents(target_system, target_patch)?;

    let restored_current = apply_user_data_patch_and_preferences(
        canonical_defaults,
        archive_current_patch,
        preferences,
    )?;
    let restored_default = apply_user_data_patch_and_preferences(
        canonical_defaults,
        archive_default_patch,
        preferences,
    )?;
    let current = split_system_patch_documents(&restored_current)?;
    let default = split_system_patch_documents(&restored_default)?;
    if current.system != default.system {
        return Err("archive current and default states produce different System documents".into());
    }

    let mut system = target_system.clone();
    preferences::overlay_projection(&mut system, &restored_current)?;
    if system["runtimeConfig"]["usb"]["dataRole"].as_str() == Some("host") {
        system["runtimeConfig"]["usb"]["midiOutEnabled"] = Value::Bool(false);
        system["runtimeConfig"]["audioOutputs"]["usb"] = Value::Bool(false);
    }

    compose_system_patch_documents(&system, &current.patch)?;
    compose_system_patch_documents(&system, &default.patch)?;
    Ok(UserDataArchiveReconstruction {
        system,
        current_patch: current.patch,
        default_patch: default.patch,
    })
}

fn manifest_for_validated_user_data_bundle(
    bundle: &UserDataBundle,
) -> Result<Vec<UserDataManifestEntry>, String> {
    format::manifest(bundle)
}

pub fn media_reference_from_bytes(
    kind: UserDataMediaKind,
    id: String,
    display_name: String,
    bytes: &[u8],
) -> Result<UserDataMediaReference, String> {
    let reference = UserDataMediaReference {
        id,
        kind,
        display_name,
        size: bytes.len() as u64,
        sha256: format::sha256_hex(bytes),
    };
    validation::media_reference(&reference)?;
    Ok(reference)
}

fn normalize_patch(patch: Value, canonical_defaults: &Value) -> Result<Value, String> {
    let normalized = normalize_user_data_patch_payload(patch, canonical_defaults)?;
    if format::json_bytes(&normalized)?.len() > USER_DATA_MAX_ITEM_BYTES {
        return Err("user-data musical state exceeds its size limit".into());
    }
    Ok(normalized)
}

fn validate_canonical_patch(
    patch: &Value,
    canonical_defaults: &Value,
    path: &str,
) -> Result<(), String> {
    let patch = with_added_keys(&without_retired_keys(patch));
    let normalized = normalize_user_data_patch_payload(patch.clone(), canonical_defaults)
        .map_err(|error| format!("{path}: {error}"))?;
    if normalized != patch {
        return Err(format!("{path} is not a canonical patch"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
