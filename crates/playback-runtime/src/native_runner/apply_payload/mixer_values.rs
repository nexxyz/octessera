use super::super::config_dto::{FxBusDto, FxSlotDto, MixerDto};
use super::super::type_memory::TypeMemory;
use super::super::{FxSlot, NativeFxBus, Value};

pub(super) fn apply_mixer_payload(
    mixer: Option<&MixerDto>,
    fx_buses: &mut [NativeFxBus],
    global_fx: GlobalFxSlots<'_>,
) {
    let Some(mixer) = mixer else {
        return;
    };
    for (payload, bus) in mixer.buses.iter().flatten().zip(fx_buses.iter_mut()) {
        apply_fx_bus_payload(payload, bus);
    }
    let slots = mixer
        .master
        .as_ref()
        .and_then(|master| master.slots.as_ref());
    let (types, params, memory) = global_fx;
    for (index, payload) in slots.into_iter().flatten().take(types.len()).enumerate() {
        let mut slot = FxSlot {
            fx_type: std::mem::take(&mut types[index]),
            params: params[index].take(),
            memory: std::mem::take(&mut memory[index]),
        };
        apply_fx_slot_payload(Some(payload), &mut slot, false);
        (types[index], params[index], memory[index]) = (slot.fx_type, slot.params, slot.memory);
    }
}

/// The master slots' types, params and remembered params, as the runner keeps them.
pub(in crate::native_runner) type GlobalFxSlots<'a> =
    (&'a mut [String], &'a mut [Value], &'a mut [TypeMemory]);

fn apply_fx_bus_payload(payload: &FxBusDto, bus: &mut NativeFxBus) {
    let [slot1, slot2, slot3] = &mut bus.slots;
    apply_fx_slot_payload(payload.slot1.as_ref(), slot1, true);
    apply_fx_slot_payload(payload.slot2.as_ref(), slot2, true);
    if let Some(payload) = &payload.slot3 {
        apply_fx_slot_payload(Some(payload), slot3, true);
    } else {
        *slot3 = FxSlot::default();
    }
    if let Some(pan_pos) = payload.pan_pos {
        bus.pan_pos = pan_pos.min(32);
    }
    if let Some(volume_pct) = payload.volume_pct {
        bus.volume_pct = volume_pct.min(100);
    }
    if let Some(auto_name) = payload.auto_name {
        bus.auto_name = auto_name;
    }
    if let Some(name) = &payload.name {
        bus.name.clone_from(name);
    }
}

/// Loads a bus (`bus`) or master slot: its type, that type's params, and the params of each
/// other type the payload names.
fn apply_fx_slot_payload(slot: Option<&FxSlotDto>, target: &mut FxSlot, bus: bool) {
    let Some(slot) = slot else {
        return;
    };
    let valid = |kind: &str| {
        if bus {
            crate::native_menu::is_valid_fx_bus_slot_type(kind)
        } else {
            crate::native_menu::is_valid_global_fx_slot_type(kind)
        }
    };
    if let Some(kind) = &slot.r#type {
        target.fx_type = if valid(kind) {
            kind.clone()
        } else {
            "none".into()
        };
    }
    let params = |kind: &str| {
        slot.types
            .get(kind)
            .filter(|params| params.is_object())
            .map(|params| sanitized_fx_params(params, kind))
    };
    if let Some(params) = params(&target.fx_type) {
        target.params = params;
    }
    target.memory = TypeMemory::from_members(
        slot.types
            .keys()
            .filter(|kind| **kind != target.fx_type && *kind != "none" && valid(kind))
            .filter_map(|kind| Some((kind.clone(), params(kind)?))),
    );
}

fn sanitized_fx_params(params: &Value, slot_type: &str) -> Value {
    if slot_type == "delay" {
        crate::delay_timing::normalized_delay_params(
            &crate::delay_timing::strip_invalid_timing_metadata(slot_type, params),
        )
    } else {
        let mut params = crate::delay_timing::strip_invalid_timing_metadata(slot_type, params);
        if realtime_engine::synth::fx_listens_to_source(slot_type) {
            let Some(object) = params.as_object_mut() else {
                return params;
            };
            if !matches!(
                object.get("sourceTap").and_then(Value::as_str),
                Some("pre" | "post")
            ) {
                object.insert("sourceTap".into(), Value::from("pre"));
            }
        }
        params
    }
}

#[cfg(test)]
mod tests {
    use super::sanitized_fx_params;
    use serde_json::json;

    /// A saved Delay drops another type's Phase Lock and Phase rows on load, as every other type
    /// does.
    #[test]
    fn a_delay_drops_stray_lfo_timing_rows() {
        let params = json!({ "timeMs": 250, "timeMode": 1, "timeNote": 5, "phaseLock": true, "phaseDeg": 90 });
        let loaded = sanitized_fx_params(&params, "delay");
        assert!(loaded.get("phaseLock").is_none() && loaded.get("phaseDeg").is_none());
        assert_eq!(loaded["timeMs"], 250);
        assert_eq!(loaded["timeMode"], 1);
        assert_eq!(loaded["timeNote"], 5);
    }
}
