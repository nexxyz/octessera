use super::binding_tree::{binding_group_from_items, binding_tree_from_menu_item};
use super::link::MAPPINGS_LABEL;
use super::link_arp::arp_group;
use super::link_axis::source_group;
use super::link_delay_stamps::delay_stamps_group;
use super::link_sections::{
    events_group, global_link_lfos_group, scanning_group, trigger_probability_group,
};
use super::model_root::tempo_items;
use super::note_mapping::note_mapping_binding_rows;
use super::{bool_item, group, NativeMenuConfig, NativeMenuItem};
use crate::native_runner::{ModulationAxis, NativeLinkLayer, ScanMode};

/// BPM, Swing and the Mappings' own settings, which follow the layers in the Link menu as in its
/// picker list.
pub(super) fn link_global_binding_items(config: &NativeMenuConfig) -> Vec<NativeMenuItem> {
    let mut lfos = global_link_lfos_group(config);
    for lfo in &mut lfos.children {
        lfo.children.retain(|row| row.children.is_empty());
        for row in &mut lfo.children {
            row.label = format!("{} {}", lfo.label, row.label);
        }
    }
    let cc_inverts = (0..config.midi_cc_mappings.len()).map(|slot| {
        let label = format!("CC{}", slot + 1);
        let key = format!("midiCc.{slot}.invert");
        let row = bool_item(format!("{label} Invert"), key, false);
        group(label, vec![row])
    });
    let mappings = [lfos, group("MIDI CC In", cc_inverts.collect())];
    tempo_items(config)
        .iter()
        .filter_map(binding_tree_from_menu_item)
        .chain(binding_group_from_items(MAPPINGS_LABEL, &mappings))
        .collect()
}

/// The group of what follows `source` in a layer's Link with its two mapping slots' Invert rows, as
/// the menu shows it.
fn source_binding_group(
    index: usize,
    prefix: &str,
    source: ModulationAxis,
    sense: &NativeLinkLayer,
) -> NativeMenuItem {
    let mut item = source_group(prefix, source, sense);
    item.children.extend((0..2).map(|slot| {
        let axis = source.wire_name();
        bool_item(
            format!("{} Slot {} Invert", source.short_label(), slot + 1),
            format!("layers.{index}.paramMods.{axis}.{slot}.invert"),
            false,
        )
    }));
    item
}

/// Layer `index`'s Link menu with every conditional row shown, as binding targets.
pub(super) fn link_binding_group(
    index: usize,
    label: &str,
    config: &NativeMenuConfig,
) -> Option<NativeMenuItem> {
    let mut sense = NativeLinkLayer::clone(config.link_layers.get(index)?);
    sense.scan_mode = ScanMode::Scanning;
    sense.scan_sections = sense.scan_sections.max(2);
    for lane in sense.lanes_mut().into_iter().flatten() {
        lane.enabled = true;
    }
    let prefix = format!("layers.{index}.link");
    let mut items = vec![
        scanning_group(&prefix, &sense),
        events_group(&prefix, &sense, &[]),
        trigger_probability_group(index, &prefix, &sense),
        delay_stamps_group(index, &prefix, &sense),
        note_mapping_binding_rows(index, &prefix, &sense),
    ];
    items.extend(
        ModulationAxis::ALL.map(|source| source_binding_group(index, &prefix, source, &sense)),
    );
    items.push(arp_group(index, &sense.arp, true));
    binding_group_from_items(label, &items)
}
