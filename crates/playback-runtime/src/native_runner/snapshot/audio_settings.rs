use super::super::type_memory::TypeMemory;
use super::super::{
    instrument_payload_without_kit, json, NativeFxBus, NativeInstrumentSlot, NativeRunner, Value,
    PAN_POSITION_COUNT,
};

pub(super) fn audio_payload(
    instruments: &[NativeInstrumentSlot],
    buses: &[NativeFxBus],
    slots: &[String],
    params: &[Value],
) -> Value {
    json!({
        "instruments": instruments.iter().map(instrument_engine_payload).collect::<Vec<_>>(),
        "mixer": mixer_payload(buses, slots, params, &[], engine_fx_slot),
        "panPositions": PAN_POSITION_COUNT,
    })
}

pub(in crate::native_runner) fn mixer_payload(
    buses: &[NativeFxBus],
    slots: &[String],
    params: &[Value],
    memory: &[TypeMemory],
    slot_payload: fn(&str, &Value, &TypeMemory) -> Value,
) -> Value {
    let bus_slot =
        |slot: &super::super::FxSlot| slot_payload(&slot.fx_type, &slot.params, &slot.memory);
    json!({
        "buses": buses.iter().map(|bus| json!({
            "name": bus.name,
            "slot1": bus_slot(&bus.slots[0]),
            "slot2": bus_slot(&bus.slots[1]),
            "slot3": bus_slot(&bus.slots[2]),
            "pan": bus.pan_pos, "volumePct": bus.volume_pct, "autoName": bus.auto_name
        })).collect::<Vec<_>>(),
        "master": {
            "slots": slots.iter().enumerate().map(|(index, slot_type)| {
                let params = params.get(index).unwrap_or(&Value::Null);
                let memory = memory.get(index).cloned().unwrap_or_default();
                slot_payload(slot_type, params, &memory)
            }).collect::<Vec<_>>()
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
fn engine_fx_slot(slot_type: &str, params: &Value, _: &TypeMemory) -> Value {
    json!({ "type": slot_type, "params": params })
}

impl NativeRunner {
    pub(in crate::native_runner) fn instrument_audio_config(&self, index: usize) -> Option<Value> {
        self.instruments.get(index).map(instrument_engine_payload)
    }

    pub(in crate::native_runner) fn audio_snapshot_payload(&self) -> Value {
        audio_payload(
            &self.instruments,
            &self.fx_buses,
            &self.global_fx_slots,
            &self.global_fx_params,
        )
    }
}
