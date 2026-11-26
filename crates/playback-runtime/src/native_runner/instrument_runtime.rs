use super::*;

/// A layer row's trigger; its note-on carries no length of its own, as the instrument it plays
/// sets that.
pub(super) fn trigger_target(slot: usize, action: TriggerAction, velocity: u8) -> TriggerTarget {
    let action = if slot >= INSTRUMENT_COUNT {
        TriggerAction::None
    } else {
        action
    };
    TriggerTarget {
        action,
        channel: slot.min(15) as u8,
        velocity,
        duration_ms: 0,
    }
}

pub(super) fn slot_payload(slot: usize) -> Value {
    if slot >= INSTRUMENT_COUNT {
        Value::String("none".into())
    } else {
        Value::from(slot as u64)
    }
}
