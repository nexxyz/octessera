//! Where a patch document holds each typed slot's type blocks: saving trims the blocks of the
//! types a slot is not using to what differs from their defaults, and loading fills them back.

use super::instrument_audio_payload::instrument_audio_payload;
use super::instrument_type::INSTRUMENT_TYPE_BLOCKS;
use super::type_memory::{fill_from_defaults, saved_diff};
use super::{InstrumentDto, InstrumentType, NativeInstrumentSlot, Value, INSTRUMENT_COUNT};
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

/// Keeps of each unused type block only what differs from its defaults, dropping a block that
/// holds nothing else.
pub(super) fn trim_inactive_type_blocks(patch: &mut Value) {
    for (index, instrument) in instruments_mut(patch) {
        let blocks = inactive_instrument_blocks(instrument, index).collect::<Vec<_>>();
        let Some(object) = instrument.as_object_mut() else {
            continue;
        };
        for (block, defaults) in blocks {
            match object
                .get(block)
                .and_then(|value| saved_diff(value, defaults))
            {
                Some(diff) => object.insert(block.into(), diff),
                None => object.remove(block),
            };
        }
    }
}

/// Gives each unused type block every field its save left out, from that type's defaults.
pub(super) fn fill_inactive_type_blocks(document: &mut Value) {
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
}
