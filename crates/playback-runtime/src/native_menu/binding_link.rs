use super::binding_tree::{binding_action, binding_group_from_items};
use super::link::MAPPINGS_LABEL;
use super::link_arp::arp_group;
use super::link_axis::source_group;
use super::link_delay_stamps::delay_stamps_group;
use super::link_sections::{events_group, scanning_group, trigger_probability_group};
use super::note_mapping::note_mapping_binding_rows;
use super::{bool_item, group, NativeMenuConfig, NativeMenuItem};
use crate::native_runner::{ModulationAxis, NativeLinkLayer, ScanMode};
use crate::timing_units::LFO_PERIOD_OPTIONS;

/// BPM, Swing and the Mappings' own settings, which follow the layers in the Link menu as in its
/// picker list.
pub(super) fn link_global_binding_items(
    config: &NativeMenuConfig,
    target: &str,
) -> Vec<NativeMenuItem> {
    vec![
        binding_action(
            "BPM",
            "transport.bpm",
            "number",
            Some(40),
            Some(240),
            Some(1),
            vec![],
            target,
        ),
        binding_action(
            "Swing A",
            "transport.swingA",
            "number",
            Some(1),
            Some(7),
            Some(1),
            vec![],
            target,
        ),
        binding_action(
            "Swing B",
            "transport.swingB",
            "number",
            Some(1),
            Some(7),
            Some(1),
            vec![],
            target,
        ),
        group(
            MAPPINGS_LABEL,
            vec![
                group(
                    "LFOs",
                    (0..config.link_lfos.len())
                        .map(|index| lfo_settings(index, target))
                        .collect(),
                ),
                group(
                    "MIDI CC In",
                    (0..config.midi_cc_mappings.len())
                        .map(|slot| {
                            let label = format!("CC{}", slot + 1);
                            let invert = format!("midiCc.{slot}.invert");
                            let row = switch(&format!("{label} Invert"), &invert, target);
                            group(label, vec![row])
                        })
                        .collect(),
                ),
            ],
        ),
    ]
}

/// An LFO's Enabled, Period and Depth; its Target is no binding target.
fn lfo_settings(index: usize, target: &str) -> NativeMenuItem {
    let label = format!("LFO{}", index + 1);
    let key = |field: &str| format!("linkLfos.{index}.{field}");
    group(
        label.clone(),
        vec![
            switch(&format!("{label} Enabled"), &key("enabled"), target),
            binding_action(
                &format!("{label} Period"),
                &key("period"),
                "enum",
                None,
                None,
                None,
                LFO_PERIOD_OPTIONS.to_vec(),
                target,
            ),
            binding_action(
                &format!("{label} Depth"),
                &key("depthPct"),
                "number",
                Some(0),
                Some(100),
                Some(1),
                vec![],
                target,
            ),
        ],
    )
}

fn switch(label: &str, key: &str, target: &str) -> NativeMenuItem {
    binding_action(label, key, "bool", None, None, None, vec![], target)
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
    target: &str,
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
    binding_group_from_items(label, &items, target)
}
