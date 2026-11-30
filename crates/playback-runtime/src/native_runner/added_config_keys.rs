use super::config_documents::SYSTEM_DOCUMENT_KIND;
use super::CONFIG_KIND;
use crate::native_menu::NativeMenuNoteGate;
use serde_json::{Map, Value};

pub(super) const SYSTEM_DOCUMENTS: &[&str] = &[SYSTEM_DOCUMENT_KIND, CONFIG_KIND];
pub(super) const PATCH_DOCUMENTS: &[&str] = &[super::PATCH_KIND, CONFIG_KIND];

struct AddedKey {
    kinds: &'static [&'static str],
    path: &'static [&'static str],
    default: fn() -> Value,
}

const ADDED_RUNTIME_KEYS: [AddedKey; 17] = [
    AddedKey {
        kinds: SYSTEM_DOCUMENTS,
        path: &["midi", "notesIn"],
        default: || Value::Bool(true),
    },
    AddedKey {
        kinds: SYSTEM_DOCUMENTS,
        path: &["midi", "notesThru"],
        default: || Value::Bool(false),
    },
    AddedKey {
        kinds: SYSTEM_DOCUMENTS,
        path: &["midi", "notesInTranspose"],
        default: || Value::Bool(false),
    },
    AddedKey {
        kinds: SYSTEM_DOCUMENTS,
        path: &["midi", "sendInstruments"],
        default: || Value::String("midi".into()),
    },
    AddedKey {
        kinds: SYSTEM_DOCUMENTS,
        path: &["perfViewAtBoot"],
        default: || Value::Bool(false),
    },
    AddedKey {
        kinds: SYSTEM_DOCUMENTS,
        path: &["perfViewOnBack"],
        default: || Value::Bool(true),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "scanLanes"],
        default: || Value::String("poly".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "mapping", "activate", "delay"],
        default: || Value::String("0".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "mapping", "stable", "delay"],
        default: || Value::String("0".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "mapping", "deactivate", "delay"],
        default: || Value::String("0".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "noteOff"],
        default: || Value::String("ignore".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "gateMode"],
        default: || Value::String("ms".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "gateMs"],
        default: || Value::from(NativeMenuNoteGate::default().ms),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "gateNote"],
        default: || Value::String(NativeMenuNoteGate::default().note.into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "sample", "slots", "*", "loopFadeMs"],
        default: || Value::from(10),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "arp", "speed"],
        default: || Value::String("1/16".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "arp", "timing"],
        default: || Value::String("synced".into()),
    },
];

/// Loading fills each runtime key in `ADDED_RUNTIME_KEYS` with its default when a document of
/// one of its kinds was saved before the key existed, so an update carries old settings over;
/// a `*` step stands for every item of an array. An entry stays for good. Removing, renaming,
/// or re-ranging a saved key still means normalizing the existing stores, unless the key only
/// needs dropping (`retired_config_keys`).
/// Patches saved before every instrument carried a tile stamp with a `level` get the
/// defaults the same way, a layer saved before Note Preview gets what picking its behavior
/// sets, and one saved before Live Inst plays its presses where its On played them.
pub(crate) fn with_added_keys(document: &Value) -> Value {
    let mut upgraded = with_runtime_keys(document, &ADDED_RUNTIME_KEYS);
    if is_kind(document, PATCH_DOCUMENTS) {
        super::config_schema::normalize_missing_tile_stamps(&mut upgraded);
        default_missing_note_previews(&mut upgraded);
        default_missing_live_insts(&mut upgraded);
    }
    upgraded
}

/// Live Inst for a layer saved without one: the On event's instrument when the On plays a note,
/// else none, so a press plays where it played before.
fn default_missing_live_insts(document: &mut Value) {
    let Some(layers) = document
        .get_mut("runtimeConfig")
        .and_then(|runtime| runtime.get_mut("layers"))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for link in layers
        .iter_mut()
        .filter_map(|layer| layer.get_mut("link").and_then(Value::as_object_mut))
    {
        let on = link
            .get("mapping")
            .and_then(|mapping| mapping.get("activate"));
        let plays = on.and_then(|on| on.get("action")).and_then(Value::as_str) == Some("note_on");
        let slot = on
            .and_then(|on| on.get("slot"))
            .filter(|_| plays)
            .cloned()
            .unwrap_or_else(|| Value::String("none".into()));
        link.entry("liveInst").or_insert(slot);
    }
}

/// Note Preview for a layer saved without one: on for grid sequencers and generative worlds,
/// off for Keys, Looper, None and the games, as a behavior pick sets it.
fn default_missing_note_previews(document: &mut Value) {
    let Some(layers) = document
        .get_mut("runtimeConfig")
        .and_then(|runtime| runtime.get_mut("layers"))
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    for layer in layers {
        let previews = layer
            .pointer("/build/behaviorId")
            .and_then(Value::as_str)
            .and_then(platform_core::get_native_behavior)
            .is_none_or(|behavior| {
                matches!(
                    behavior.play_style(),
                    platform_core::PlayStyle::GridSequencer | platform_core::PlayStyle::Generative
                )
            });
        if let Some(link) = layer.get_mut("link").and_then(Value::as_object_mut) {
            link.entry("notePreview").or_insert(Value::Bool(previews));
        }
    }
}

pub(super) fn is_kind(document: &Value, kinds: &[&str]) -> bool {
    document
        .get("kind")
        .and_then(Value::as_str)
        .is_some_and(|kind| kinds.contains(&kind))
}

fn with_runtime_keys(document: &Value, keys: &[AddedKey]) -> Value {
    let mut upgraded = document.clone();
    for key in keys.iter().filter(|key| is_kind(document, key.kinds)) {
        let Some((name, parents)) = key.path.split_last() else {
            continue;
        };
        if let Some(runtime) = upgraded.get_mut("runtimeConfig") {
            for_each_object(runtime, parents, &mut |object| {
                object.entry(name.to_string()).or_insert_with(key.default);
            });
        }
    }
    upgraded
}

/// Visits every object `path` leads to from `value`, where a `*` step enters each array item.
pub(super) fn for_each_object(
    value: &mut Value,
    path: &[&str],
    visit: &mut dyn FnMut(&mut Map<String, Value>),
) {
    match path.split_first() {
        None => {
            if let Some(object) = value.as_object_mut() {
                visit(object);
            }
        }
        Some((&"*", rest)) => {
            for item in value.as_array_mut().into_iter().flatten() {
                for_each_object(item, rest, visit);
            }
        }
        Some((step, rest)) => {
            if let Some(child) = value.get_mut(*step) {
                for_each_object(child, rest, visit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{compose_local_system_patch_documents, split_system_patch_documents};
    use super::{
        with_added_keys, with_runtime_keys, AddedKey, ADDED_RUNTIME_KEYS, PATCH_DOCUMENTS,
        SYSTEM_DOCUMENTS,
    };
    use serde_json::{json, Value};

    const PI_DEFAULT: &str = include_str!("../../../../config/generated/pi/default.json");
    const DESKTOP_DEFAULT: &str = include_str!("../../../../config/generated/desktop/default.json");

    /// The value at `path`, reading a `*` step at the first array item that has the rest.
    fn value_at<'a>(document: &'a Value, path: &[&str]) -> Option<&'a Value> {
        fn step<'a>(value: &'a Value, path: &[&str]) -> Option<&'a Value> {
            match path.split_first() {
                None => Some(value),
                Some((&"*", rest)) => value.as_array()?.iter().find_map(|item| step(item, rest)),
                Some((key, rest)) => step(value.get(*key)?, rest),
            }
        }
        step(&document["runtimeConfig"], path)
    }

    #[test]
    fn every_added_key_defaults_to_the_shipped_value() {
        for shipped in [PI_DEFAULT, DESKTOP_DEFAULT] {
            let full: Value = serde_json::from_str(shipped).unwrap();
            for key in &ADDED_RUNTIME_KEYS {
                assert_eq!(value_at(&full, key.path), Some(&(key.default)()));
            }
        }
    }

    #[test]
    fn a_layer_saved_before_note_preview_gets_its_behaviors_play_style() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_patch = documents.patch.clone();
        for layer in old_patch["runtimeConfig"]["layers"].as_array_mut().unwrap() {
            layer["link"].as_object_mut().unwrap().remove("notePreview");
        }
        let upgraded = with_added_keys(&old_patch);
        for layer in upgraded["runtimeConfig"]["layers"].as_array().unwrap() {
            let behavior = layer["build"]["behaviorId"].as_str().unwrap();
            let expected = !matches!(behavior, "keys" | "looper" | "none" | "pong" | "blockout");
            assert_eq!(layer["link"]["notePreview"], json!(expected), "{behavior}");
        }
    }

    /// A layer saved before Live Inst plays its presses on its On's instrument when the On plays
    /// a note, and nowhere when it does not.
    #[test]
    fn a_layer_saved_before_live_inst_plays_its_presses_where_its_on_played_them() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_patch = documents.patch.clone();
        let layers = old_patch["runtimeConfig"]["layers"].as_array_mut().unwrap();
        for (index, layer) in layers.iter_mut().enumerate() {
            let link = &mut layer["link"];
            link.as_object_mut().unwrap().remove("liveInst");
            link["mapping"]["activate"]["slot"] = json!((index + 3) % 8);
        }
        layers[1]["link"]["mapping"]["activate"]["action"] = json!("none");
        layers[2]["link"]["mapping"]["activate"]["slot"] = json!("none");

        let composed = compose_local_system_patch_documents(&documents.system, &old_patch)
            .expect("a patch saved before Live Inst loads");
        let live = composed["runtimeConfig"]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|layer| layer["link"]["liveInst"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            live,
            [
                json!(3),
                json!("none"),
                json!("none"),
                json!(6),
                json!(7),
                json!(0),
                json!(1),
                json!(2)
            ]
        );
    }

    #[test]
    fn a_system_saved_before_an_added_key_loads_with_its_default() {
        let full: Value = serde_json::from_str(PI_DEFAULT).unwrap();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_system = documents.system.clone();
        old_system["runtimeConfig"]["midi"]
            .as_object_mut()
            .unwrap()
            .remove("notesIn");

        assert_eq!(with_added_keys(&old_system), documents.system);
        let composed = compose_local_system_patch_documents(&old_system, &documents.patch)
            .expect("an old System without midi.notesIn loads");
        assert_eq!(composed["runtimeConfig"]["midi"]["notesIn"], json!(true));
    }

    #[test]
    fn an_added_key_keeps_a_saved_value_and_stays_in_its_own_document() {
        let keys = [
            AddedKey {
                kinds: SYSTEM_DOCUMENTS,
                path: &["midi", "notesIn"],
                default: || Value::Bool(true),
            },
            AddedKey {
                kinds: PATCH_DOCUMENTS,
                path: &["patchOnly"],
                default: || json!(1),
            },
        ];
        let system = json!({
            "kind": "octessera.system",
            "runtimeConfig": { "midi": { "notesIn": false } }
        });
        assert_eq!(with_runtime_keys(&system, &keys), system);
        let patch = json!({ "kind": "octessera.patch", "runtimeConfig": {} });
        assert_eq!(
            with_runtime_keys(&patch, &keys),
            json!({ "kind": "octessera.patch", "runtimeConfig": { "patchOnly": 1 } })
        );
    }
}
