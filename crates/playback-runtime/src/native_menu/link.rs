use crate::native_runner::NativeLinkLayer;

use super::link_axis::{axis_group, AxisMenuConfig};
use super::link_sections::{
    arp_group, events_group, global_link_lfos_group, scanning_group, trigger_probability_group,
};
use super::note_mapping::note_mapping_group;
use super::{bool_item, group, parameter_picker_group, NativeMenuConfig, NativeMenuItem};
pub(super) fn link_layer_group(
    index: usize,
    label: String,
    instrument_options: &[String],
    sense: &NativeLinkLayer,
    config: &NativeMenuConfig,
) -> NativeMenuItem {
    let prefix = format!("layers.{index}.link");
    let instrument_options = link_instrument_options(instrument_options);
    group(
        label,
        vec![
            scanning_group(&prefix, sense),
            events_group(&prefix, sense, &instrument_options),
            trigger_probability_group(index, &prefix, sense),
            note_mapping_group(index, &prefix, sense),
            axis_group_with_param_mods(
                index,
                &format!("{prefix}.x"),
                "X Axis",
                "x",
                config,
                axis_menu_config(sense, "x"),
            ),
            axis_group_with_param_mods(
                index,
                &format!("{prefix}.y"),
                "Y Axis",
                "y",
                config,
                axis_menu_config(sense, "y"),
            ),
            arp_group(&format!("{prefix}.arp"), &sense.arp),
            bool_item("Seeded", format!("{prefix}.seeded"), sense.seeded),
        ],
    )
}

pub(super) fn axis_menu_config<'a>(sense: &'a NativeLinkLayer, axis: &str) -> AxisMenuConfig<'a> {
    if axis == "x" {
        AxisMenuConfig {
            offset_limit: 7,
            pitch_enabled: sense.x_pitch_enabled,
            pitch_steps: sense.x_pitch_steps,
            restart_each_section: sense.x_pitch_restart_each_section,
            velocity: &sense.x_velocity,
            filter_cutoff: &sense.x_filter_cutoff,
            filter_resonance: &sense.x_filter_resonance,
        }
    } else {
        AxisMenuConfig {
            offset_limit: 7,
            pitch_enabled: sense.y_pitch_enabled,
            pitch_steps: sense.y_pitch_steps,
            restart_each_section: sense.y_pitch_restart_each_section,
            velocity: &sense.y_velocity,
            filter_cutoff: &sense.y_filter_cutoff,
            filter_resonance: &sense.y_filter_resonance,
        }
    }
}

pub(super) fn link_instrument_options(instrument_labels: &[String]) -> Vec<String> {
    std::iter::once("none".to_string())
        .chain(instrument_labels.iter().cloned())
        .collect()
}

pub(super) fn link_root_items(config: &NativeMenuConfig) -> Vec<NativeMenuItem> {
    vec![
        super::system_aux::aux_mappings_group(config),
        global_link_lfos_group(config),
        super::link_midi_cc::midi_cc_in_group(config),
    ]
}

fn axis_group_with_param_mods(
    layer_index: usize,
    prefix: &str,
    label: &str,
    axis: &str,
    config: &NativeMenuConfig,
    axis_config: AxisMenuConfig<'_>,
) -> NativeMenuItem {
    let mut item = axis_group(prefix, label, axis_config);
    item.children
        .splice(0..0, param_mod_axis_children(layer_index, axis, config));
    item
}

fn param_mod_axis_children(
    layer_index: usize,
    axis: &str,
    config: &NativeMenuConfig,
) -> Vec<NativeMenuItem> {
    let prefix = format!("layers.{layer_index}.paramMods.{axis}");
    let bindings = config
        .param_mods
        .get(layer_index)
        .cloned()
        .unwrap_or_default();
    let (slot1, slot2) = if axis == "x" {
        (bindings.x[0].as_ref(), bindings.x[1].as_ref())
    } else {
        (bindings.y[0].as_ref(), bindings.y[1].as_ref())
    };
    vec![
        parameter_picker_group("Slot 1", format!("param:{layer_index}:{axis}:0"), slot1),
        bool_item(
            "Slot 1 Invert",
            format!("{prefix}.0.invert"),
            slot1.map(|binding| binding.invert).unwrap_or(false),
        ),
        parameter_picker_group("Slot 2", format!("param:{layer_index}:{axis}:1"), slot2),
        bool_item(
            "Slot 2 Invert",
            format!("{prefix}.1.invert"),
            slot2.map(|binding| binding.invert).unwrap_or(false),
        ),
    ]
}
