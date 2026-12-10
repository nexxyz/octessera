use super::binding_tree::{binding_action, binding_group_from_items};
use super::link_axis::axis_group;
use super::link_delay_stamps::delay_stamps_group;
use super::link_sections::{arp_group, events_group, scanning_group, trigger_probability_group};
use super::note_mapping::note_mapping_binding_rows;
use super::{NativeMenuConfig, NativeMenuItem};
use crate::native_runner::{NativeLinkLayer, ScanMode};

/// BPM, Swing and Vel Scale, which follow the layers in the Link menu as in its picker list.
pub(super) fn link_global_binding_items(target: &str) -> Vec<NativeMenuItem> {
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
        binding_action(
            "Velocity Scale",
            "sound.velocityScalePct",
            "number",
            Some(0),
            Some(200),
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
    for axis in [&mut sense.x, &mut sense.y] {
        for lane in [
            &mut axis.velocity,
            &mut axis.filter_cutoff,
            &mut axis.filter_resonance,
        ] {
            lane.enabled = true;
        }
    }
    let prefix = format!("layers.{index}.link");
    let items = [
        scanning_group(&prefix, &sense),
        events_group(&prefix, &sense, &[]),
        trigger_probability_group(index, &prefix, &sense),
        delay_stamps_group(index, &prefix, &sense),
        note_mapping_binding_rows(index, &prefix, &sense),
        axis_group(&format!("{prefix}.x"), "X Axis", &sense.x),
        axis_group(&format!("{prefix}.y"), "Y Axis", &sense.y),
        arp_group(&format!("{prefix}.arp"), &sense.arp),
    ];
    binding_group_from_items(label, &items, target)
}
