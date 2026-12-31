use super::{
    UserDataBundle, UserDataManifestEntry, UserDataManifestEntryKind, UserDataMediaKind,
    UserDataMediaReference, USER_DATA_MAX_ITEM_BYTES, USER_DATA_MAX_MANIFEST_ENTRIES,
};
use serde::{Serialize, Serializer};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(super) fn manifest(bundle: &UserDataBundle) -> Result<Vec<UserDataManifestEntry>, String> {
    let mut entries = vec![
        json_entry(
            "metadata.json",
            UserDataManifestEntryKind::Metadata,
            &bundle.metadata,
        )?,
        json_entry(
            "state/current.json",
            UserDataManifestEntryKind::CurrentState,
            &KeySorted(&bundle.current_state.patch),
        )?,
        json_entry(
            "state/default.json",
            UserDataManifestEntryKind::DefaultState,
            &KeySorted(&bundle.default_state.patch),
        )?,
        json_entry(
            "preferences/delta.json",
            UserDataManifestEntryKind::Preferences,
            &bundle.preferences,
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
                    &KeySorted(&preset.patch),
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
    serde_json::to_vec(bundle).map_err(|error| error.to_string())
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
    value: &impl Serialize,
) -> Result<UserDataManifestEntry, String> {
    let bytes = serde_json::to_vec(value).map_err(|error| error.to_string())?;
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

pub(super) fn key_sorted<S: Serializer>(value: &Value, serializer: S) -> Result<S::Ok, S::Error> {
    KeySorted(value).serialize(serializer)
}

pub(super) fn key_sorted_entries<S: Serializer>(
    entries: &BTreeMap<String, Value>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_map(entries.iter().map(|(key, value)| (key, KeySorted(value))))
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
