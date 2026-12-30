use crate::native_runner::{ModulationAxis, NativeLinkLayer};

use super::link_arp::arp_group;
use super::link_axis::source_group;
use super::link_delay_stamps::delay_stamps_group;
use super::link_sections::{
    events_group, global_link_lfos_group, scanning_group, trigger_probability_group,
};
use super::note_mapping::note_mapping_group;
use super::{
    bool_item, group, parameter_picker_group, shown_while, NativeMenuConfig, NativeMenuItem,
};
use platform_core::ShownWhile;

pub(super) const MAPPINGS_LABEL: &str = "Mappings";

pub(super) fn link_layer_group(
    index: usize,
    label: String,
    instrument_options: &[String],
    sense: &NativeLinkLayer,
    config: &NativeMenuConfig,
) -> NativeMenuItem {
    let prefix = format!("layers.{index}.link");
    let instrument_options = link_instrument_options(instrument_options);
    let mut children = vec![
        scanning_group(&prefix, sense),
        events_group(&prefix, sense, &instrument_options),
        trigger_probability_group(index, &prefix, sense),
        delay_stamps_group(index, &prefix, sense),
        note_mapping_group(index, &prefix, sense),
    ];
    children.extend(ModulationAxis::ALL.map(|source| {
        let mut item = source_group(&prefix, source, sense);
        item.children
            .extend(mapping_slot_rows(index, source, config));
        item
    }));
    children.push(arp_group(index, &sense.arp, false));
    children.push(bool_item(
        "Seeded",
        format!("{prefix}.seeded"),
        sense.seeded,
    ));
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

/// The two mapping slots that follow `source`, each a target with its Invert.
fn mapping_slot_rows(
    layer_index: usize,
    source: ModulationAxis,
    config: &NativeMenuConfig,
) -> Vec<NativeMenuItem> {
    let axis = source.wire_name();
    let prefix = format!("layers.{layer_index}.paramMods.{axis}");
    let bindings = config
        .param_mods
        .get(layer_index)
        .cloned()
        .unwrap_or_default();
    let [slot1, slot2] = bindings.slots(source).each_ref().map(Option::as_ref);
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
