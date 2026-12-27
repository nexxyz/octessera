use crate::native_runner::{NativeLinkAxis, NativeLinkLayer};

use super::link_arp::arp_group;
use super::link_axis::{axis_group, intensity_group};
use super::link_delay_stamps::delay_stamps_group;
use super::link_sections::{
    change_at_item, events_group, global_link_lfos_group, scanning_group, trigger_probability_group,
};
use super::note_mapping::note_mapping_group;
use super::{
    bool_item, group, parameter_picker_group, shown_while, NativeMenuConfig, NativeMenuItem,
};
use platform_core::ShownWhile;

pub(super) const MAPPINGS_LABEL: &str = "Mappings";

/// Layer `index`'s Change At, which a layer without a behavior does not show.
pub(super) fn change_at_row(config: &NativeMenuConfig, index: usize) -> Option<NativeMenuItem> {
    let has_behavior = !config.behavior_target_items.get(index)?.is_empty();
    has_behavior
        .then(|| change_at_item(&format!("layers.{index}.link"), &config.link_layers[index]))
}

pub(super) fn link_layer_group(
    index: usize,
    label: String,
    instrument_options: &[String],
    sense: &NativeLinkLayer,
    config: &NativeMenuConfig,
) -> NativeMenuItem {
    let prefix = format!("layers.{index}.link");
    let instrument_options = link_instrument_options(instrument_options);
    let mut children = Vec::from_iter(change_at_row(config, index));
    children.extend([
        scanning_group(&prefix, sense),
        events_group(&prefix, sense, &instrument_options),
        trigger_probability_group(index, &prefix, sense),
        delay_stamps_group(index, &prefix, sense),
        note_mapping_group(index, &prefix, sense),
        axis_group_with_param_mods(
            index,
            &format!("{prefix}.x"),
            "X Axis",
            "x",
            config,
            &sense.x,
        ),
        axis_group_with_param_mods(
            index,
            &format!("{prefix}.y"),
            "Y Axis",
            "y",
            config,
            &sense.y,
        ),
        intensity_group_with_param_mods(index, &prefix, config, sense),
        arp_group(index, &sense.arp, false),
        bool_item("Seeded", format!("{prefix}.seeded"), sense.seeded),
    ]);
    group(label, children)
}

pub(super) fn link_instrument_options(instrument_labels: &[String]) -> Vec<String> {
    std::iter::once("none".to_string())
        .chain(instrument_labels.iter().cloned())
        .collect()
}

pub(super) fn link_mappings_group(config: &NativeMenuConfig) -> NativeMenuItem {
    group(
        MAPPINGS_LABEL,
        vec![
            super::system_aux::aux_mappings_group(config),
            global_link_lfos_group(config),
            super::link_midi_cc::midi_cc_in_group(config),
        ],
    )
}

/// The Mappings group among the Link section's rows.
pub(super) fn link_mappings_mut(link: &mut NativeMenuItem) -> Option<&mut NativeMenuItem> {
    link.children
        .iter_mut()
        .find(|item| item.label == MAPPINGS_LABEL)
}

fn axis_group_with_param_mods(
    layer_index: usize,
    prefix: &str,
    label: &str,
    axis: &str,
    config: &NativeMenuConfig,
    axis_config: &NativeLinkAxis,
) -> NativeMenuItem {
    let mut item = axis_group(prefix, label, axis_config);
    item.children
        .extend(param_mod_axis_children(layer_index, axis, config));
    item
}

fn intensity_group_with_param_mods(
    layer_index: usize,
    prefix: &str,
    config: &NativeMenuConfig,
    sense: &NativeLinkLayer,
) -> NativeMenuItem {
    let mut item = intensity_group(&format!("{prefix}.intensity"), &sense.intensity);
    item.children
        .extend(param_mod_axis_children(layer_index, "intensity", config));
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
    let slots = match axis {
        "x" => &bindings.x,
        "y" => &bindings.y,
        _ => &bindings.intensity,
    };
    let (slot1, slot2) = (slots[0].as_ref(), slots[1].as_ref());
    vec![
        parameter_picker_group("Slot 1", format!("param:{layer_index}:{axis}:0"), slot1),
        shown_while(
            ShownWhile::TargetPicked,
            bool_item(
                "Slot 1 Invert",
                format!("{prefix}.0.invert"),
                slot1.map(|binding| binding.invert).unwrap_or(false),
            ),
        ),
        parameter_picker_group("Slot 2", format!("param:{layer_index}:{axis}:1"), slot2),
        shown_while(
            ShownWhile::TargetPicked,
            bool_item(
                "Slot 2 Invert",
                format!("{prefix}.1.invert"),
                slot2.map(|binding| binding.invert).unwrap_or(false),
            ),
        ),
    ]
}
