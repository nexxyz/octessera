use super::super::fx_param_specs::fx_field_param;
use super::super::play_fx::config::{
    is_play_fx_target, play_fx_default_params, play_fx_fixed_row_silenced, play_fx_param_specs,
    play_fx_types, PlayFxConfig,
};
use super::super::type_memory::TypeMemory;
use super::super::{derive_bus_name, Value, PAN_POSITION_COUNT};
use super::value::{apply_fx_param_binding_value, apply_fx_slot_type_value, apply_u8_value};
use crate::native_menu::{is_valid_fx_bus_slot_type, is_valid_global_fx_slot_type};

pub(super) fn apply_fx_bus_binding_value(
    bus: &mut super::super::NativeFxBus,
    slot: &str,
    field: &str,
    value: Value,
) -> bool {
    let changed = match (slot, field) {
        ("bus", "pan") => apply_u8_value(&mut bus.pan_pos, value, PAN_POSITION_COUNT - 1),
        ("bus", "volume") => apply_u8_value(&mut bus.volume_pct, value, 100),
        (slot, field) => {
            let Some(slot) = slot
                .strip_prefix("slot")
                .and_then(super::super::NativeFxBus::slot_index)
                .and_then(|index| bus.slots.get_mut(index))
            else {
                return false;
            };
            if field == "type" {
                let slot = (&mut slot.fx_type, &mut slot.params, &mut slot.memory);
                apply_fx_slot_type_value(slot, value, is_valid_fx_bus_slot_type)
            } else if let Some(param) = fx_field_param(&slot.fx_type, field) {
                apply_fx_param_binding_value(&slot.fx_type, &mut slot.params, param, value)
            } else {
                false
            }
        }
    };
    if changed {
        if bus.auto_name {
            bus.name = derive_bus_name(bus);
        }
        return true;
    }
    false
}

pub(super) fn apply_global_fx_binding_value(
    (slots, params, memory): super::super::apply_payload::GlobalFxSlots<'_>,
    index: usize,
    field: &str,
    value: Value,
) -> bool {
    let (Some(slot), Some(slot_params), Some(memory)) = (
        slots.get_mut(index),
        params.get_mut(index),
        memory.get_mut(index),
    ) else {
        return false;
    };
    if field == "type" {
        let slot = (slot, slot_params, memory);
        return apply_fx_slot_type_value(slot, value, is_valid_global_fx_slot_type);
    }
    fx_field_param(slot, field)
        .is_some_and(|param| apply_fx_param_binding_value(slot, slot_params, param, value))
}

pub(super) fn apply_play_fx_binding_value(
    (selected, memory): (&mut PlayFxConfig, &mut TypeMemory),
    field: &str,
    value: Value,
) -> bool {
    match field {
        "type" => {
            let Some(value) = value
                .as_str()
                .filter(|value| play_fx_types().any(|known| known == *value))
            else {
                return false;
            };
            if selected.fx_type == value {
                return false;
            }
            let params = memory.switch(
                &selected.fx_type,
                selected.params_value(),
                value,
                play_fx_default_params,
            );
            *selected = PlayFxConfig::with_params(value, &selected.target_key, &params);
            true
        }
        "target" => {
            let Some(value) = value.as_str().filter(|value| is_play_fx_target(value)) else {
                return false;
            };
            if selected.target_key == value {
                return false;
            }
            selected.target_key = value.into();
            true
        }
        field => {
            let Some(key) = fx_field_param(&selected.fx_type, field) else {
                return false;
            };
            let mode = |row: &str| selected.params.get(row).copied();
            if play_fx_fixed_row_silenced(&selected.fx_type, &mode, key) {
                return false;
            }
            let Some(value) = value.as_f64() else {
                return false;
            };
            let Some(spec) = play_fx_param_specs(&selected.fx_type)
                .iter()
                .find(|spec| spec.key == key)
            else {
                return false;
            };
            let value = (value.round() as i64).clamp(i64::from(spec.min), i64::from(spec.max));
            selected.params.insert(key.into(), value) != Some(value)
        }
    }
}
