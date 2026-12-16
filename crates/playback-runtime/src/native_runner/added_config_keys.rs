use super::config_documents::SYSTEM_DOCUMENT_KIND;
use super::CONFIG_KIND;
use serde_json::{json, Map, Value};

pub(super) const SYSTEM_DOCUMENTS: &[&str] = &[SYSTEM_DOCUMENT_KIND, CONFIG_KIND];
pub(super) const PATCH_DOCUMENTS: &[&str] = &[super::PATCH_KIND, CONFIG_KIND];

struct AddedKey {
    kinds: &'static [&'static str],
    path: &'static [&'static str],
    default: fn() -> Value,
}

/// The Seed and the per-layer Seeded flags, unseeded at Seed 1, and the keys 0.9.0 added to every
/// layer's Link: its Delay Stamps, unpainted, and Note Mapping's Mode, Tile Note and Level, Vel
/// Levels and note stamps, in Scale mode with no tile stamped; Polyphony, which System took
/// over from the patch in 0.9.4; the Custom Arp's steps, Degrees, Direction and Length, a
/// rising run in the layer's key over all eight steps; and a Drum kit's Base Vel and Vel Levels
/// switch, at 127 and on so a kit saved before them plays its tiles as it did; the Transpose
/// page's Bend Glide, at 80 ms; each instrument's Vibrato, off at its default settings; its
/// Glide and Unison, off at Time 0 and one voice; and a MIDI Drum's Gate Mode and Gate Note, in
/// ms mode so its saved Gate (or Off) plays as it did.
const ADDED_RUNTIME_KEYS: &[AddedKey] = &[
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &[super::random_streams::RANDOM_SEED_KEY],
        default: || Value::from(super::random_streams::DEFAULT_RANDOM_SEED),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "build", "seeded"],
        default: || Value::Bool(false),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "seeded"],
        default: || Value::Bool(false),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "delayStamps"],
        default: || {
            let stamp = json!({ "delay": "0", "retriggerCount": 0 });
            Value::Array(vec![stamp; super::delay_stamps::DELAY_STAMP_COUNT])
        },
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "delayStampTiles"],
        default: || Value::Array(vec![Value::from(0); super::GRID_WIDTH * super::GRID_HEIGHT]),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "pitch", "mode"],
        default: || Value::String("scale".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "pitch", "tileStamp"],
        default: || json!({ "note": 60, "level": null }),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "pitch", "velocityLevels"],
        default: || json!({ "high": 120, "medium": 85, "low": 45 }),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "pitch", "noteStamps"],
        default: || Value::Array(vec![Value::Null; super::GRID_WIDTH * super::GRID_HEIGHT]),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "arp", "customSteps"],
        default: || super::ArpPattern::default().steps_payload(),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "arp", "degrees"],
        default: || Value::String("layer_key".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "arp", "direction"],
        default: || Value::String("forward".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "arp", "length"],
        default: || Value::from(super::link_arp_pattern::PATTERN_STEPS),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "x", "bend"],
        default: || super::link_payload::value_lane_payload(&super::NativeValueLane::bend_default()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "y", "bend"],
        default: || super::link_payload::value_lane_payload(&super::NativeValueLane::bend_default()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "bendRange"],
        default: || Value::from(super::slot_bend::DEFAULT_BEND_RANGE),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "vibrato"],
        default: || super::vibrato::NativeVibrato::default().payload(),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "glide"],
        default: || super::glide_unison::NativeGlideUnison::default().glide_payload(),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "unison"],
        default: || super::glide_unison::NativeGlideUnison::default().unison_payload(),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "drum", "baseVelocity"],
        default: || Value::from(127),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "drum", "velocityLevelsEnabled"],
        default: || Value::Bool(true),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "midiDrum", "gateMode"],
        default: || Value::String("ms".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "midiDrum", "gateNote"],
        default: || {
            Value::String(
                crate::native_menu::NativeMenuNoteGate::default()
                    .note
                    .into(),
            )
        },
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["bendGlideMs"],
        default: || Value::from(super::slot_bend::DEFAULT_BEND_GLIDE_MS),
    },
    AddedKey {
        kinds: SYSTEM_DOCUMENTS,
        path: &["sound", "voiceStealingMode"],
        default: || Value::String("auto-balanced".into()),
    },
];

/// Unit tests also run the added-key path on one System key and one more patch key in every
/// layer.
const TEST_ADDED_KEYS: &[AddedKey] = &[
    AddedKey {
        kinds: SYSTEM_DOCUMENTS,
        path: &["midi", "notesIn"],
        default: || Value::Bool(true),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "scanLanes"],
        default: || Value::String("poly".into()),
    },
];

fn added_keys() -> impl Iterator<Item = &'static AddedKey> {
    let test_keys = if cfg!(test) { TEST_ADDED_KEYS } else { &[] };
    ADDED_RUNTIME_KEYS.iter().chain(test_keys)
}

/// Loading fills each runtime key in `ADDED_RUNTIME_KEYS` with its default when a document of
/// one of its kinds was saved before the key existed, so an update carries old settings over;
/// a `*` step stands for every item of an array. Removing, renaming, or re-ranging a saved key
/// still means normalizing the existing stores, unless the key only needs dropping
/// (`retired_config_keys`). A patch saved before 0.9.0 first takes two upgrade steps: its On
/// row's Delay and Retrig become stamp 1 (`link_timing_upgrade`), and its rows and targets follow
/// the renamed and moved menu rows (`menu_key_upgrade`).
pub(crate) fn with_added_keys(document: &Value) -> Value {
    let mut upgraded = document.clone();
    if is_kind(document, PATCH_DOCUMENTS) {
        super::link_timing_upgrade::move_link_timing_into_stamps(&mut upgraded);
        super::menu_key_upgrade::upgrade_menu_keys(&mut upgraded);
        super::typed_slot_key_upgrade::upgrade_typed_slot_keys(&mut upgraded);
        super::typed_slot_documents::fill_inactive_type_blocks(&mut upgraded);
        fill_play_fx_params(&mut upgraded);
    }
    for key in added_keys().filter(|key| is_kind(document, key.kinds)) {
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

/// Gives the selected Play FX and every stamp each param their type added after they were saved
/// at its default, as Stutter's, Trance Gate's and Dub Throw's Mode, Hz or ms and Note rows in
/// 0.9.6, so they sound as before.
fn fill_play_fx_params(document: &mut Value) {
    let Some(play_fx) = document
        .pointer_mut("/runtimeConfig/playFx")
        .and_then(Value::as_object_mut)
    else {
        return;
    };
    let mut blocks = Vec::new();
    for (key, value) in play_fx.iter_mut() {
        match key.as_str() {
            "selected" => blocks.push((value, None)),
            "assignments" => blocks.extend(
                value
                    .as_array_mut()
                    .into_iter()
                    .flatten()
                    .filter_map(|stamp| Some((stamp.get_mut("config")?, Some("params")))),
            ),
            _ => {}
        }
    }
    for (config, params_key) in blocks {
        let Some(fx_type) = config.get("fxType").and_then(Value::as_str) else {
            continue;
        };
        let Value::Object(defaults) = super::play_fx::config::play_fx_default_params(fx_type)
        else {
            continue;
        };
        let params_key = params_key.unwrap_or(fx_type).to_string();
        if let Some(params) = config.get_mut(params_key).and_then(Value::as_object_mut) {
            for (key, default) in defaults {
                params.entry(key).or_insert(default);
            }
        }
    }
}

pub(super) fn is_kind(document: &Value, kinds: &[&str]) -> bool {
    document
        .get("kind")
        .and_then(Value::as_str)
        .is_some_and(|kind| kinds.contains(&kind))
}

/// Visits every object `path` leads to from `value`, where a `*` step enters each array item.
pub(super) fn for_each_object(
    value: &mut Value,
    path: &[&str],
    visit: &mut dyn FnMut(&mut Map<String, Value>),
) {
    for_each_value(value, path, &mut |value| {
        if let Some(object) = value.as_object_mut() {
            visit(object);
        }
    });
}

/// Visits every value `path` leads to from `value`, where a `*` step enters each array item.
pub(super) fn for_each_value(value: &mut Value, path: &[&str], visit: &mut dyn FnMut(&mut Value)) {
    match path.split_first() {
        None => visit(value),
        Some((&"*", rest)) => {
            for item in value.as_array_mut().into_iter().flatten() {
                for_each_value(item, rest, visit);
            }
        }
        Some((step, rest)) => {
            if let Some(child) = value.get_mut(*step) {
                for_each_value(child, rest, visit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{compose_system_patch_documents, split_system_patch_documents};
    use super::{added_keys, with_added_keys};
    use serde_json::{json, Value};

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
        for full in [crate::pi_default_config(), crate::desktop_default_config()] {
            let mut runner = super::super::NativeRunner::new(Default::default()).unwrap();
            runner.apply_config_payload(full.clone()).unwrap();
            let saved = runner.config_payload();
            for key in added_keys() {
                // Kits saved before Base Vel load at 127; new kits ship at 96.
                if key.path == ["instruments", "*", "drum", "baseVelocity"] {
                    assert_eq!((key.default)(), Value::from(127));
                    continue;
                }
                // The shipped config leaves the MIDI Drum blocks to their saved defaults.
                let shipped = value_at(&full, key.path).or_else(|| value_at(&saved, key.path));
                assert_eq!(shipped, Some(&(key.default)()), "{:?}", key.path);
            }
        }
    }

    #[test]
    fn a_document_saved_before_an_added_key_loads_with_its_default() {
        let full: Value = crate::pi_default_config();
        let documents = split_system_patch_documents(&full).unwrap();
        let mut old_system = documents.system.clone();
        old_system["runtimeConfig"]["midi"]
            .as_object_mut()
            .unwrap()
            .remove("notesIn");
        let mut old_patch = documents.patch.clone();
        for layer in old_patch["runtimeConfig"]["layers"].as_array_mut().unwrap() {
            layer["link"].as_object_mut().unwrap().remove("scanLanes");
        }

        let composed = compose_system_patch_documents(&old_system, &old_patch)
            .expect("documents saved before the added keys load");
        assert_eq!(
            composed,
            compose_system_patch_documents(&documents.system, &documents.patch).unwrap()
        );
    }

    #[test]
    fn an_added_key_keeps_a_saved_value_and_stays_in_its_own_document() {
        let system = json!({
            "kind": "octessera.system",
            "runtimeConfig": { "midi": { "notesIn": false }, "layers": [{ "link": {} }] }
        });
        assert_eq!(with_added_keys(&system), system);
        let stamped = json!({ "delayStamps": [], "delayStampTiles": [] });
        let patch = json!({
            "kind": "octessera.patch",
            "runtimeConfig": { "midi": {}, "layers": [{ "link": stamped }, { "link": stamped }] }
        });
        let link = json!({
            "delayStamps": [], "delayStampTiles": [], "scanLanes": "poly", "seeded": false
        });
        assert_eq!(
            with_added_keys(&patch),
            json!({
                "kind": "octessera.patch",
                "runtimeConfig": {
                    "midi": {},
                    "randomSeed": 1,
                    "bendGlideMs": 80,
                    "layers": [{ "link": link }, { "link": link }]
                }
            })
        );
    }
}
