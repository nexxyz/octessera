//! Where a patch document holds each typed slot's type blocks: saving trims the blocks of the
//! types a slot is not using to what differs from their defaults, and loading fills them back.
//! An instrument holds a block for every type; an FX slot and the Play FX editor only for the
//! types they played. A layer's unused behavior blocks need no filling: a behavior takes its own
//! defaults for every setting a block leaves out; the playing behavior's block loads in full.

use super::added_config_keys::instrument_block_added_keys;
use super::behavior_settings::{behavior_default_settings, full_behavior_block, is_behavior_block};
use super::instrument_audio_payload::instrument_audio_payload;
use super::instrument_type::INSTRUMENT_TYPE_BLOCKS;
use super::play_fx::config::play_fx_default_params;
use super::type_memory::{fill_from_defaults, saved_diff};
use super::{
    fx_default_params, InstrumentDto, InstrumentType, NativeInstrumentSlot, Value, INSTRUMENT_COUNT,
};
use std::sync::OnceLock;

/// Each slot's fresh instrument as a patch saves it, every type block at its defaults.
fn instrument_defaults(index: usize) -> Option<&'static Value> {
    static FRESH: OnceLock<Vec<Value>> = OnceLock::new();
    FRESH
        .get_or_init(|| {
            (0..INSTRUMENT_COUNT)
                .map(|index| {
                    let payload = instrument_audio_payload(&NativeInstrumentSlot::new(index));
                    serde_json::from_value::<InstrumentDto>(payload)
                        .and_then(serde_json::to_value)
                        .expect("a fresh instrument saves")
                })
                .collect()
        })
        .get(index)
}

/// The blocks of `instrument` that its type does not use, each with its defaults.
fn inactive_instrument_blocks(
    instrument: &Value,
    index: usize,
) -> impl Iterator<Item = (&'static str, &'static Value)> {
    let active = instrument
        .get("type")
        .and_then(Value::as_str)
        .and_then(InstrumentType::from_wire_name)
        .and_then(InstrumentType::type_block);
    let defaults = instrument_defaults(index);
    INSTRUMENT_TYPE_BLOCKS
        .into_iter()
        .map(|(_, block)| block)
        .filter(move |block| Some(*block) != active)
        .filter_map(move |block| Some((block, defaults?.get(block)?)))
}

fn instruments_mut(document: &mut Value) -> impl Iterator<Item = (usize, &mut Value)> {
    document
        .get_mut("runtimeConfig")
        .and_then(|runtime| runtime.get_mut("instruments"))
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .enumerate()
}

type SlotObject = serde_json::Map<String, Value>;

/// A slot that keeps a block per effect it played: the slot, the field naming its type, and
/// the defaults of a type's block.
type EffectSlot<'a> = (&'a mut SlotObject, &'static str, fn(&str) -> Value);

/// Each bus and Global FX slot of `document`, and its Play FX editor.
fn effect_slots_mut(document: &mut Value) -> Vec<EffectSlot<'_>> {
    let Some(runtime) = document
        .get_mut("runtimeConfig")
        .and_then(Value::as_object_mut)
    else {
        return Vec::new();
    };
    let mut slots: Vec<EffectSlot<'_>> = Vec::new();
    for (key, value) in runtime.iter_mut() {
        match key.as_str() {
            "mixer" => slots.extend(
                fx_slots_mut(value)
                    .map(|slot| (slot, "type", fx_default_params as fn(&str) -> Value)),
            ),
            "playFx" => slots.extend(
                value
                    .get_mut("selected")
                    .and_then(Value::as_object_mut)
                    .map(|selected| {
                        (
                            selected,
                            "fxType",
                            play_fx_default_params as fn(&str) -> Value,
                        )
                    }),
            ),
            _ => {}
        }
    }
    slots
}

/// Each bus and Global FX slot of a `mixer`.
fn fx_slots_mut(mixer: &mut Value) -> impl Iterator<Item = &mut SlotObject> {
    let mut slots = Vec::new();
    for (key, value) in mixer.as_object_mut().into_iter().flatten() {
        match key.as_str() {
            "buses" => slots.extend(
                value
                    .as_array_mut()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_object_mut)
                    .flat_map(|bus| {
                        bus.iter_mut()
                            .filter(|(key, _)| key.starts_with("slot"))
                            .filter_map(|(_, slot)| slot.as_object_mut())
                    }),
            ),
            "master" => slots.extend(
                value
                    .get_mut("slots")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_object_mut),
            ),
            _ => {}
        }
    }
    slots.into_iter()
}

/// The effect types `slot` remembers besides the one it plays.
fn remembered_types(slot: &SlotObject, type_field: &str) -> Vec<String> {
    let active = slot.get(type_field).and_then(Value::as_str);
    slot.keys()
        .filter(|key| *key != type_field && *key != "targetKey" && Some(key.as_str()) != active)
        .cloned()
        .collect()
}

/// Keeps of each unused type block only what differs from its defaults, dropping a block that
/// holds nothing else.
pub(super) fn trim_inactive_type_blocks(patch: &mut Value) {
    for (slot, type_field, defaults) in effect_slots_mut(patch) {
        for kind in remembered_types(slot, type_field) {
            match saved_diff(&slot[&kind], &defaults(&kind)) {
                Some(diff) => slot.insert(kind, diff),
                None => slot.remove(&kind),
            };
        }
    }
    for (index, instrument) in instruments_mut(patch) {
        let blocks = inactive_instrument_blocks(instrument, index).collect::<Vec<_>>();
        let Some(object) = instrument.as_object_mut() else {
            continue;
        };
        for (block, defaults) in blocks {
            let Some(value) = object.get(block) else {
                continue;
            };
            match saved_diff(value, defaults) {
                Some(mut diff) => {
                    // A kept block loads a missing added key at its old value, not the default.
                    for (name, missing) in instrument_block_added_keys(block) {
                        if value.get(name).is_some_and(|saved| *saved != missing) {
                            diff[name] = value[name].clone();
                        }
                    }
                    object.insert(block.into(), diff)
                }
                None => object.remove(block),
            };
        }
    }
    let layers = patch
        .pointer_mut("/runtimeConfig/layers")
        .and_then(Value::as_array_mut);
    for build in layers
        .into_iter()
        .flatten()
        .filter_map(|layer| layer.get_mut("build")?.as_object_mut())
    {
        let active = build.get("behaviorId").cloned();
        let remembered = build
            .keys()
            .filter(|key| Some(Value::from(key.as_str())) != active)
            .filter(|key| is_behavior_block(key))
            .cloned()
            .collect::<Vec<_>>();
        for behavior_id in remembered {
            match saved_diff(
                &build[&behavior_id],
                &behavior_default_settings(&behavior_id),
            ) {
                Some(diff) => build.insert(behavior_id, diff),
                None => build.remove(&behavior_id),
            };
        }
    }
}

/// Gives each type block every field its save left out: an unused type's and an effect's from
/// that type's defaults, as for a field the type gained after the save, and the playing
/// behavior's from its saved world first.
pub(super) fn fill_type_blocks(document: &mut Value) {
    for (slot, type_field, defaults) in effect_slots_mut(document) {
        let active = slot
            .get(type_field)
            .and_then(Value::as_str)
            .map(String::from);
        for kind in remembered_types(slot, type_field).into_iter().chain(active) {
            let defaults = defaults(&kind);
            if let Some(value) = slot.get_mut(&kind) {
                fill_from_defaults(value, &defaults);
            }
        }
    }
    for (index, instrument) in instruments_mut(document) {
        let blocks = inactive_instrument_blocks(instrument, index).collect::<Vec<_>>();
        let Some(object) = instrument.as_object_mut() else {
            continue;
        };
        for (block, defaults) in blocks {
            let value = object
                .entry(block)
                .or_insert_with(|| Value::Object(Default::default()));
            fill_from_defaults(value, defaults);
        }
    }
    let layers = document
        .pointer_mut("/runtimeConfig/layers")
        .and_then(Value::as_array_mut);
    for build in layers
        .into_iter()
        .flatten()
        .filter_map(|layer| layer.get_mut("build")?.as_object_mut())
    {
        let Some(active) = build.get("behaviorId").and_then(Value::as_str) else {
            continue;
        };
        let active = active.to_string();
        if let Some(block) = build.get(&active).filter(|block| block.is_object()) {
            let full = full_behavior_block(&active, block, build.get("savedState"));
            build.insert(active, full);
        }
    }
}
