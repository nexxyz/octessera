use super::binding_tree::{binding_action, binding_group_from_items};
use super::link::axis_menu_config;
use super::link_axis::axis_group;
use super::link_sections::{arp_group, events_group, scanning_group, trigger_probability_group};
use super::note_mapping::note_mapping_group;
use super::{NativeMenuConfig, NativeMenuItem};
use crate::native_runner::{NativeLinkLayer, ScanMode};

/// BPM and Swing, which head the Link menu as they head its picker list.
pub(super) fn tempo_binding_items(target: &str) -> Vec<NativeMenuItem> {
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
    ]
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
    sense.x_pitch_enabled = true;
    sense.y_pitch_enabled = true;
    for lane in [
        &mut sense.x_velocity,
        &mut sense.x_filter_cutoff,
        &mut sense.x_filter_resonance,
        &mut sense.y_velocity,
        &mut sense.y_filter_cutoff,
        &mut sense.y_filter_resonance,
    ] {
        lane.enabled = true;
    }
    let prefix = format!("layers.{index}.link");
    let items = [
        scanning_group(&prefix, &sense),
        events_group(&prefix, &sense, &[]),
        trigger_probability_group(index, &prefix, &sense),
        note_mapping_group(index, &prefix, &sense),
        axis_group(
            &format!("{prefix}.x"),
            "X Axis",
            axis_menu_config(&sense, "x"),
        ),
        axis_group(
            &format!("{prefix}.y"),
            "Y Axis",
            axis_menu_config(&sense, "y"),
        ),
        arp_group(&format!("{prefix}.arp"), &sense.arp),
    ];
    binding_group_from_items(label, &items, target)
}
