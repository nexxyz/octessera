use super::fx_params::fx_param_items;
use super::options::{FX_BUS_SLOT_OPTIONS, GLOBAL_FX_SLOT_OPTIONS};
use super::{
    bool_item, enum_item, group, number_item, selected_index, signal_item, text_item,
    NativeMenuItem, TypedSlot,
};
use crate::native_runner::NativeFxBus;
use platform_core::GLOBAL_FX_SLOT_COUNT;
use realtime_engine::synth::SignalSource;

pub(crate) const FX_BUSES_LABEL: &str = "FX Buses";
pub(crate) const GLOBAL_FX_LABEL: &str = "Global FX";

pub(super) fn fx_buses_group(buses: &[NativeFxBus], bpm: u16) -> NativeMenuItem {
    group(
        FX_BUSES_LABEL,
        buses
            .iter()
            .enumerate()
            .map(|(bus_index, bus)| {
                let prefix = format!("mixer.buses.{bus_index}");
                group(
                    format!("B{}: {}", bus_index + 1, bus.name),
                    vec![
                        fx_slot_group(
                            slot_group_label(1, &bus.slots[0].fx_type),
                            &format!("{prefix}.slot1"),
                            &bus.slots[0].fx_type,
                            &bus.slots[0].params,
                            TypedSlot::BusFx {
                                bus: bus_index,
                                slot: 0,
                            },
                            bpm,
                        ),
                        fx_slot_group(
                            slot_group_label(2, &bus.slots[1].fx_type),
                            &format!("{prefix}.slot2"),
                            &bus.slots[1].fx_type,
                            &bus.slots[1].params,
                            TypedSlot::BusFx {
                                bus: bus_index,
                                slot: 1,
                            },
                            bpm,
                        ),
                        fx_slot_group(
                            slot_group_label(3, &bus.slots[2].fx_type),
                            &format!("{prefix}.slot3"),
                            &bus.slots[2].fx_type,
                            &bus.slots[2].params,
                            TypedSlot::BusFx {
                                bus: bus_index,
                                slot: 2,
                            },
                            bpm,
                        ),
                        number_item(
                            "Volume",
                            format!("{prefix}.volume"),
                            i32::from(bus.volume_pct),
                            0,
                            100,
                            1,
                        ),
                        number_item(
                            "Pan",
                            format!("{prefix}.pan"),
                            i32::from(bus.pan_pos),
                            0,
                            32,
                            1,
                        ),
                        signal_item(
                            format!("signal.bus.{bus_index}"),
                            SignalSource::Bus(bus_index),
                        ),
                        bool_item("Auto Label", format!("{prefix}.autoName"), bus.auto_name),
                        text_item("Name", format!("{prefix}.name"), bus.name.clone(), 32),
                    ],
                )
            })
            .collect(),
    )
}

pub(super) fn global_fx_group(
    config: &[String],
    params: &[serde_json::Value],
    bpm: u16,
) -> NativeMenuItem {
    let mut children: Vec<NativeMenuItem> = (0..GLOBAL_FX_SLOT_COUNT)
        .map(|slot_index| {
            let prefix = format!("mixer.master.slots.{slot_index}");
            let slot_type = config.get(slot_index).map(String::as_str).unwrap_or("none");
            let slot_params = params.get(slot_index).unwrap_or(&serde_json::Value::Null);
            group(
                slot_group_label(slot_index + 1, slot_type),
                fx_slot_children(
                    &prefix,
                    slot_type,
                    slot_params,
                    TypedSlot::MasterFx(slot_index),
                    bpm,
                ),
            )
        })
        .collect();
    children.push(signal_item("signal.global".into(), SignalSource::Master));
    group(GLOBAL_FX_LABEL, children)
}

fn fx_slot_group(
    label: impl Into<String>,
    prefix: &str,
    slot_type: &str,
    params: &serde_json::Value,
    slot: TypedSlot,
    bpm: u16,
) -> NativeMenuItem {
    group(
        label,
        fx_slot_children(prefix, slot_type, params, slot, bpm),
    )
}

/// The rows of bus `bus`'s slot `slot` (from 0), whose keys start with `prefix`.
pub(crate) fn fx_bus_slot_children_for_key(
    prefix: &str,
    slot_type: &str,
    params: &serde_json::Value,
    (bus, slot): (usize, usize),
    bpm: u16,
) -> Vec<NativeMenuItem> {
    fx_slot_children(
        prefix,
        slot_type,
        params,
        TypedSlot::BusFx { bus, slot },
        bpm,
    )
}

pub(crate) fn global_fx_slot_children_for_key(
    prefix: &str,
    slot_type: &str,
    params: &serde_json::Value,
    slot: usize,
    bpm: u16,
) -> Vec<NativeMenuItem> {
    fx_slot_children(prefix, slot_type, params, TypedSlot::MasterFx(slot), bpm)
}

pub(crate) fn slot_group_label(slot_number: usize, slot_type: &str) -> String {
    format!(
        "Slot {slot_number}: {}",
        super::format_values::fx_type_label(slot_type)
    )
}

/// A slot's Type row, then its type's rows keyed under the type's name, then Defaults.
fn fx_slot_children(
    prefix: &str,
    slot_type: &str,
    params: &serde_json::Value,
    slot: TypedSlot,
    bpm: u16,
) -> Vec<NativeMenuItem> {
    let (options, bus_index) = match slot {
        TypedSlot::BusFx { bus, .. } => (FX_BUS_SLOT_OPTIONS, Some(bus)),
        _ => (GLOBAL_FX_SLOT_OPTIONS, None),
    };
    let mut children = vec![enum_item(
        "Type",
        format!("{prefix}.type"),
        options.to_vec(),
        selected_index(options, slot_type),
    )];
    if slot_type != "none" {
        children.extend(fx_param_items(
            slot_type,
            &format!("{prefix}.{slot_type}"),
            params,
            bus_index,
            bpm,
        ));
        children.push(super::typed_slot::defaults_item(prefix, slot));
    }
    children
}
