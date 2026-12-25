//! Drum pads written and read as a patch holds them.

use super::super::drum_pads::NativeDrumPads;
pub(in crate::native_runner) use super::super::pad::Pad;
pub(in crate::native_runner) use super::super::pad_assignment::NativePadAssignment;
use super::*;

/// Assigns `slot`'s Drum pads to the tiles of `assignments`, a kit's saved list.
pub(crate) fn assign_drum_pads(slot: &mut NativeInstrumentSlot, assignments: Value) {
    let drum = serde_json::from_value(json!({ "assignments": assignments })).unwrap();
    Arc::make_mut(&mut slot.drum_pads).assignments =
        NativeDrumPads::from_payload(&drum).assignments;
}

/// `slot`'s `drum` block as a patch saves it.
pub(crate) fn drum_block(slot: &NativeInstrumentSlot) -> Value {
    slot.drum_pads.payload_with(&slot.drum_config)
}
