use super::super::{
    instrument_payload_without_kit, json, FxSlot, NativeFxBus, NativeInstrumentSlot, NativeRunner,
    Value, PAN_POSITION_COUNT,
};

pub(super) fn audio_payload(
    instruments: &[NativeInstrumentSlot],
    buses: &[NativeFxBus],
    global_fx: &[FxSlot],
) -> Value {
    json!({
        "instruments": instruments.iter().map(instrument_engine_payload).collect::<Vec<_>>(),
        "mixer": mixer_payload(buses, global_fx, engine_fx_slot),
        "panPositions": PAN_POSITION_COUNT,
    })
}

pub(in crate::native_runner) fn mixer_payload(
    buses: &[NativeFxBus],
    global_fx: &[FxSlot],
    slot_payload: fn(&FxSlot) -> Value,
) -> Value {
    json!({
        "buses": buses.iter().map(|bus| json!({
            "name": bus.name,
            "slot1": slot_payload(&bus.slots[0]),
            "slot2": slot_payload(&bus.slots[1]),
            "slot3": slot_payload(&bus.slots[2]),
            "pan": bus.pan_pos, "volumePct": bus.volume_pct, "autoName": bus.auto_name
        })).collect::<Vec<_>>(),
        "master": {
            "slots": global_fx.iter().map(slot_payload).collect::<Vec<_>>()
        }
    })
}

/// An instrument as the engine takes it: its Vibrato Rate Note as clock pulses, and of a Drum the
/// kit without its pads.
fn instrument_engine_payload(instrument: &NativeInstrumentSlot) -> Value {
    let mut payload = instrument_payload_without_kit(instrument);
    payload["vibrato"] = instrument.vibrato.engine_payload();
    payload["drum"] = (*instrument.drum_config).clone();
    payload
}

/// An FX slot as the engine takes it: its type and that type's params.
fn engine_fx_slot(slot: &FxSlot) -> Value {
    json!({ "type": slot.fx_type, "params": slot.params })
}

impl NativeRunner {
    pub(in crate::native_runner) fn instrument_audio_config(&self, index: usize) -> Option<Value> {
        self.instruments.get(index).map(instrument_engine_payload)
    }

    pub(in crate::native_runner) fn audio_snapshot_payload(&self) -> Value {
        audio_payload(&self.instruments, &self.fx_buses, &self.global_fx)
    }
}
