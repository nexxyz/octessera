use super::config_documents::SYSTEM_DOCUMENT_KIND;
use super::json_path::for_each_object;
use super::CONFIG_KIND;
use serde_json::{json, Value};

pub(super) const SYSTEM_DOCUMENTS: &[&str] = &[SYSTEM_DOCUMENT_KIND, CONFIG_KIND];
pub(super) const PATCH_DOCUMENTS: &[&str] = &[super::PATCH_KIND, CONFIG_KIND];

struct AddedKey {
    kinds: &'static [&'static str],
    path: &'static [&'static str],
    default: fn() -> Value,
}

/// The Seed and the per-layer Seeded flags, unseeded at Seed 1, and the keys 0.9.0 added to every
/// layer's Link: its Delay Stamps, unpainted, and Note Mapping's Mode, Tile Note and note
/// stamps, in Scale mode with no tile stamped; CPU Guard, which System took
/// over from the patch in 0.9.4 as Polyphony; the Custom Arp's steps, Degrees, Direction and Length, a
/// rising run in the layer's key over all eight steps; and a Drum kit's Base Vel and Vel Levels
/// switch, at 127 and on so a kit saved before them plays its tiles as it did; the Transpose
/// page's Bend Glide, at 80 ms; each instrument's Vibrato, off at its default settings; its
/// Glide and Unison, off at Time 0 and one voice; a MIDI Drum's Gate Mode and Gate Note, in
/// ms mode so its saved Gate (or Off) plays as it did; and the Vibrato's Rate Mode, Rate Note and
/// Phase Lock of 0.9.6, in Hz so its saved Rate plays as it did; and each layer's Intensity of
/// 0.10.0, at Amount 100 and Offset 0 with its Velocity lane on from 0 to 127, so a tile at the
/// default intensity plays at the base velocity as before, its two Intensity Slots, empty, and its
/// Always Note Off, on, so its note-offs pass its Trigger Prob., and
/// each instrument's Vel Scale and Vel Curve, at 100 and linear, which leave a velocity alone;
/// and each layer's Change At, at the bar.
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
        default: || json!({ "note": 60 }),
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
        path: &["layers", "*", "link", "intensity"],
        default: || super::link_payload::intensity_payload(&super::NativeLinkIntensity::default()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "alwaysNoteOff"],
        default: || Value::Bool(true),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "paramMods", "intensity"],
        default: || Value::Array(vec![Value::Null; 2]),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "bendRange"],
        default: || Value::from(super::slot_bend::DEFAULT_BEND_RANGE),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "velocityScalePct"],
        default: || Value::from(platform_core::VelocityShape::default().scale_pct),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "velocityCurve"],
        default: || Value::from("linear"),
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
        path: &["instruments", "*", "maxVoices"],
        default: || Value::from(super::glide_unison::NativeGlideUnison::default().max_voices()),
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
        kinds: PATCH_DOCUMENTS,
        path: &["launchAt"],
        default: || Value::from(super::launch::DEFAULT_LAUNCH_AT.wire_name()),
    },
    AddedKey {
        kinds: SYSTEM_DOCUMENTS,
        path: &["sound", "voiceStealingMode"],
        default: || Value::String("auto-balanced".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "vibrato", "rateMode"],
        default: || Value::from(0),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "vibrato", "rateNote"],
        default: || Value::from(super::vibrato::RATE_NOTE_ROW.default),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["instruments", "*", "vibrato", "phaseLock"],
        default: || Value::Bool(true),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "scanMapping"],
        default: || Value::String("continue".into()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "changeAt"],
        default: || Value::String("bar".into()),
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

/// Each key added to an instrument's type block `block` after release, with the value a saved
/// block without it loads at.
pub(super) fn instrument_block_added_keys(block: &str) -> impl Iterator<Item = (&str, Value)> {
    added_keys()
        .filter(|key| is_kind_of(key.kinds, PATCH_DOCUMENTS))
        .filter_map(move |key| match key.path {
            ["instruments", "*", added_block, name] if *added_block == block => {
                Some((*name, (key.default)()))
            }
            _ => None,
        })
}

pub(crate) fn raise_old_fixed_voice_caps(document: &mut Value) {
    if let Some(mode) = document.pointer_mut("/runtimeConfig/sound/voiceStealingMode") {
        if *mode == "fixed12" || *mode == "fixed16" {
            *mode = Value::String("fixed32".into());
        }
    }
}

fn is_kind_of(kinds: &[&str], wanted: &[&str]) -> bool {
    kinds.iter().any(|kind| wanted.contains(kind))
}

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
/// the renamed and moved menu rows (`menu_key_upgrade`). A System, or a backup's System
/// preferences, saved with CPU Guard at the 12 or 16 voices it held before 0.9.7 loads at Max 32.
pub(crate) fn with_added_keys(document: &Value) -> Value {
    let mut upgraded = document.clone();
    let patch = is_kind(document, PATCH_DOCUMENTS);
    if is_kind(document, SYSTEM_DOCUMENTS) {
        raise_old_fixed_voice_caps(&mut upgraded);
    }
    if patch {
        super::link_timing_upgrade::move_link_timing_into_stamps(&mut upgraded);
        super::menu_key_upgrade::upgrade_menu_keys(&mut upgraded);
        super::typed_slot_key_upgrade::upgrade_typed_slot_keys(&mut upgraded);
        super::delay_time_upgrade::number_delay_times(&mut upgraded);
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
    // A saved type block takes an added key's default before the rest of its type's defaults,
    // so a parked one loads as an active one does.
    if patch {
        super::typed_slot_documents::fill_type_blocks(&mut upgraded);
        fill_play_fx_stamp_params(&mut upgraded);
    }
    upgraded
}

/// Gives every Play FX stamp each param its type added after it was saved at its default, as
/// Stutter's, Trance Gate's and Dub Throw's Mode, Hz or ms and Note rows in 0.9.6, and the Time
/// or Length Mode and Note rows of Filter Sweep, HP Riser, Tape Stop and Reverse, so it sounds
/// as before.
fn fill_play_fx_stamp_params(document: &mut Value) {
    let stamps = document
        .pointer_mut("/runtimeConfig/playFx/assignments")
        .and_then(Value::as_array_mut);
    for config in stamps
        .into_iter()
        .flatten()
        .filter_map(|stamp| stamp.get_mut("config"))
    {
        let Some(fx_type) = config.get("fxType").and_then(Value::as_str) else {
            continue;
        };
        let Value::Object(defaults) = super::play_fx::config::play_fx_default_params(fx_type)
        else {
            continue;
        };
        if let Some(params) = config.get_mut("params").and_then(Value::as_object_mut) {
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
            "delayStamps": [], "delayStampTiles": [], "scanMapping": "continue",
            "changeAt": "bar", "scanLanes": "poly", "seeded": false,
            "alwaysNoteOff": true,
            "intensity": super::super::link_payload::intensity_payload(&Default::default())
        });
        assert_eq!(
            with_added_keys(&patch),
            json!({
                "kind": "octessera.patch",
                "runtimeConfig": {
                    "midi": {},
                    "randomSeed": 1,
                    "bendGlideMs": 80,
                    "launchAt": "bar",
                    "layers": [{ "link": link }, { "link": link }]
                }
            })
        );
    }

    /// A kit parked behind another type before Base Vel existed loads at 127 like an active one,
    /// not at the 96 a new kit ships with.
    #[test]
    fn a_parked_kit_saved_before_base_vel_loads_at_127() {
        let patch = json!({
            "kind": "octessera.patch",
            "runtimeConfig": { "instruments": [
                { "type": "synth", "drum": { "kitId": "default" } },
                { "type": "drum", "drum": { "kitId": "default" } },
            ] }
        });
        let loaded = with_added_keys(&patch);
        for index in 0..2 {
            assert_eq!(
                loaded["runtimeConfig"]["instruments"][index]["drum"]["baseVelocity"],
                json!(127),
                "instrument {index}"
            );
        }
    }

    /// A parked kit saves and loads back at its Base Vel, the new-kit 96 as well as the 127 a
    /// saved block without the key loads at, also when another of its settings is changed.
    #[test]
    fn a_parked_kit_loads_back_at_its_base_vel() {
        for (base_vel, follow_pitch) in [(96, false), (96, true), (127, false), (127, true)] {
            let mut runner = super::super::NativeRunner::new(Default::default()).unwrap();
            let mut payload = runner.config_payload();
            payload["runtimeConfig"]["instruments"][1]["type"] = json!("synth");
            payload["runtimeConfig"]["instruments"][1]["drum"]["baseVelocity"] = json!(base_vel);
            payload["runtimeConfig"]["instruments"][1]["drum"]["followPitch"] = json!(follow_pitch);
            runner.apply_config_payload(payload).unwrap();
            let documents = split_system_patch_documents(&runner.config_payload()).unwrap();
            let composed =
                compose_system_patch_documents(&documents.system, &documents.patch).unwrap();
            assert_eq!(
                composed["runtimeConfig"]["instruments"][1]["drum"]["baseVelocity"],
                json!(base_vel)
            );
        }
    }
}
