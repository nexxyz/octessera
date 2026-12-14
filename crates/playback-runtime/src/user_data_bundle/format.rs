use super::{
    UserDataBundle, UserDataManifestEntry, UserDataManifestEntryKind, UserDataMediaKind,
    UserDataMediaReference, UserDataMusicalState, UserDataPreset, USER_DATA_MAX_ITEM_BYTES,
    USER_DATA_MAX_MANIFEST_ENTRIES,
};
use serde::ser::{Error, SerializeMap};
use serde::{Serialize, Serializer};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub(super) fn manifest(bundle: &UserDataBundle) -> Result<Vec<UserDataManifestEntry>, String> {
    let mut entries = vec![
        json_entry(
            "metadata.json",
            UserDataManifestEntryKind::Metadata,
            &serde_json::to_value(&bundle.metadata).map_err(|error| error.to_string())?,
        )?,
        json_entry(
            "state/current.json",
            UserDataManifestEntryKind::CurrentState,
            &bundle.current_state.patch,
        )?,
        json_entry(
            "state/default.json",
            UserDataManifestEntryKind::DefaultState,
            &bundle.default_state.patch,
        )?,
        json_entry(
            "preferences/delta.json",
            UserDataManifestEntryKind::Preferences,
            &serde_json::to_value(&bundle.preferences).map_err(|error| error.to_string())?,
        )?,
    ];
    entries.extend(
        bundle
            .presets
            .iter()
            .map(|preset| {
                json_entry(
                    &format!("presets/{}.json", preset.display_name),
                    UserDataManifestEntryKind::Preset,
                    &preset.patch,
                )
            })
            .collect::<Result<Vec<_>, _>>()?,
    );
    if bundle.media_included {
        entries.extend(bundle.media.iter().map(|reference| UserDataManifestEntry {
            path: format!(
                "media/{}/{}",
                media_kind_name(&reference.kind),
                reference.id
            ),
            kind: UserDataManifestEntryKind::Media,
            size: reference.size,
            sha256: reference.sha256.clone(),
        }));
    }
    entries.sort_by(|left, right| left.path.cmp(&right.path));
    if entries.len() > USER_DATA_MAX_MANIFEST_ENTRIES {
        return Err("user-data bundle manifest is too large".into());
    }
    Ok(entries)
}

pub(super) fn bundle_bytes(bundle: &UserDataBundle) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&SortedBundle(bundle)).map_err(|error| error.to_string())
}

pub(super) fn json_bytes(value: &Value) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&KeySorted(value)).map_err(|error| error.to_string())
}

pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn is_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

pub(super) fn media_sort_key(reference: &UserDataMediaReference) -> (&'static str, &str) {
    (media_kind_name(&reference.kind), reference.id.as_str())
}

fn json_entry(
    path: &str,
    kind: UserDataManifestEntryKind,
    value: &Value,
) -> Result<UserDataManifestEntry, String> {
    let bytes = json_bytes(value)?;
    if bytes.len() > USER_DATA_MAX_ITEM_BYTES {
        return Err(format!("manifest entry `{path}` is too large"));
    }
    Ok(UserDataManifestEntry {
        path: path.into(),
        kind,
        size: bytes.len() as u64,
        sha256: sha256_hex(&bytes),
    })
}

/// The bundle's bytes with every object's keys sorted, written straight from the bundle: the
/// patches (nearly all of it) are never copied into a second tree.
struct SortedBundle<'a>(&'a UserDataBundle);

struct SortedPreset<'a>(&'a UserDataPreset);

impl Serialize for SortedPreset<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let UserDataPreset {
            display_name,
            patch,
        } = self.0;
        let mut map = serializer.serialize_map(Some(2))?;
        map.serialize_entry("displayName", display_name)?;
        map.serialize_entry("patch", &KeySorted(patch))?;
        map.end()
    }
}

struct SortedState<'a>(&'a UserDataMusicalState);

impl Serialize for SortedState<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let UserDataMusicalState { patch } = self.0;
        let mut map = serializer.serialize_map(Some(1))?;
        map.serialize_entry("patch", &KeySorted(patch))?;
        map.end()
    }
}

impl Serialize for SortedBundle<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let UserDataBundle {
            kind,
            schema_version,
            metadata,
            manifest,
            presets,
            current_state,
            default_state,
            preferences,
            media_included,
            media,
        } = self.0;
        let small = |value: Result<Value, serde_json::Error>| value.map_err(S::Error::custom);
        let mut map = serializer.serialize_map(Some(10))?;
        map.serialize_entry("currentState", &SortedState(current_state))?;
        map.serialize_entry("defaultState", &SortedState(default_state))?;
        map.serialize_entry("kind", kind)?;
        let manifest = small(serde_json::to_value(manifest))?;
        map.serialize_entry("manifest", &KeySorted(&manifest))?;
        let media = small(serde_json::to_value(media))?;
        map.serialize_entry("media", &KeySorted(&media))?;
        map.serialize_entry("mediaIncluded", media_included)?;
        let metadata = small(serde_json::to_value(metadata))?;
        map.serialize_entry("metadata", &KeySorted(&metadata))?;
        let preferences = small(serde_json::to_value(preferences))?;
        map.serialize_entry("preferences", &KeySorted(&preferences))?;
        map.serialize_entry(
            "presets",
            &presets.iter().map(SortedPreset).collect::<Vec<_>>(),
        )?;
        map.serialize_entry("schemaVersion", schema_version)?;
        map.end()
    }
}

/// Serializes a value with every object's keys in sorted order, without copying the tree.
struct KeySorted<'a>(&'a Value);

impl Serialize for KeySorted<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            Value::Array(items) => serializer.collect_seq(items.iter().map(KeySorted)),
            Value::Object(object) => {
                let mut entries = object.iter().collect::<Vec<_>>();
                entries.sort_by(|left, right| left.0.cmp(right.0));
                serializer.collect_map(
                    entries
                        .into_iter()
                        .map(|(key, value)| (key, KeySorted(value))),
                )
            }
            other => other.serialize(serializer),
        }
    }
}

pub(super) fn media_kind_name(kind: &UserDataMediaKind) -> &'static str {
    match kind {
        UserDataMediaKind::Sample => "sample",
        UserDataMediaKind::Audio => "audio",
        UserDataMediaKind::Screen => "screen",
    }
}
