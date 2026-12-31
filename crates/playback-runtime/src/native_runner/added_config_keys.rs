use super::config_documents::SYSTEM_DOCUMENT_KIND;
use super::json_path::for_each_object;
use super::link_payload::wheel_payload;
use super::state_link::{bending_wheel_lanes, wheel_lanes};
use super::CONFIG_KIND;
use serde_json::Value;

pub(super) const SYSTEM_DOCUMENTS: &[&str] = &[SYSTEM_DOCUMENT_KIND, CONFIG_KIND];
pub(super) const PATCH_DOCUMENTS: &[&str] = &[super::PATCH_KIND, CONFIG_KIND];

struct AddedKey {
    kinds: &'static [&'static str],
    path: &'static [&'static str],
    default: fn() -> Value,
}

/// The keys 0.10.0 and later added: each layer's Intensity, at Amount 100 and Offset 0 with its
/// Velocity lane on from 0 to 127, so a tile at the default intensity plays at the base velocity as
/// before, its two Intensity Slots, empty, and its Always Note Off, on, so its note-offs pass its
/// Trigger Prob.; each instrument's Vel Scale and Vel Curve, at 100 and linear, which leave a
/// velocity alone; each layer's Pitch Wheel, bending over the whole Bend Range as a keyboard's did
/// before it, with its Mod Wheel and Pressure, all lanes off, and their Slots, empty; each layer's
/// Listen To, off, which only a behavior that listens to the sound reads, and its Mapping, at
/// Continue; and Launch At.
const ADDED_RUNTIME_KEYS: &[AddedKey] = &[
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "build", "listenTo"],
        default: || Value::String("off".into()),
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
        path: &["layers", "*", "link", "pitchWheel"],
        default: || wheel_payload(&bending_wheel_lanes()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "modWheel"],
        default: || wheel_payload(&wheel_lanes()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "pressure"],
        default: || wheel_payload(&wheel_lanes()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "paramMods", "pitchWheel"],
        default: || Value::Array(vec![Value::Null; 2]),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "paramMods", "modWheel"],
        default: || Value::Array(vec![Value::Null; 2]),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "paramMods", "pressure"],
        default: || Value::Array(vec![Value::Null; 2]),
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
        path: &["launchAt"],
        default: || Value::from(super::launch::DEFAULT_LAUNCH_AT.wire_name()),
    },
    AddedKey {
        kinds: PATCH_DOCUMENTS,
        path: &["layers", "*", "link", "scanMapping"],
        default: || Value::String("continue".into()),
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
/// (`retired_config_keys`). A patch first has its targets and clicks follow the menu rows moved
/// since 0.9.8, the oldest release an upgrade starts from (`menu_key_upgrade`).
pub(crate) fn with_added_keys(document: &Value) -> Value {
    let mut upgraded = document.clone();
    let patch = is_kind(document, PATCH_DOCUMENTS);
    if patch {
        super::menu_key_upgrade::upgrade_menu_keys(&mut upgraded);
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
    if patch {
        super::typed_slot_documents::fill_type_blocks(&mut upgraded);
    }
    upgraded
}

pub(super) fn is_kind(document: &Value, kinds: &[&str]) -> bool {
    document
        .get("kind")
        .and_then(Value::as_str)
        .is_some_and(|kind| kinds.contains(&kind))
}

#[cfg(test)]
mod tests;
