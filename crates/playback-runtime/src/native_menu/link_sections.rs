use super::{
    action_item, bool_item, enum_item, enum_item_from_strings, group, number_item,
    parameter_picker_group_numeric, selected_index, shown_while, slot_option_selected,
    wire_enum_item, NativeLinkLfoConfig, NativeMenuAction, NativeMenuConfig, NativeMenuItem,
    PlatformAction,
};
use crate::native_runner::{
    ChangeAt, NativeLinkLayer, ScanAxis, ScanDirection, ScanLanes, ScanMapping, ScanMode,
    TriggerProbabilityMode,
};
use platform_core::{ShownWhile, TriggerAction};

pub(super) fn link_lfo_group(
    label: String,
    prefix: &str,
    lfo: &NativeLinkLfoConfig,
) -> NativeMenuItem {
    group(
        label,
        vec![
            parameter_picker_group_numeric(
                "Target",
                format!("{prefix}.target"),
                lfo.target.as_ref(),
            ),
            bool_item("Enabled", format!("{prefix}.enabled"), lfo.enabled),
            shown_while(
                ShownWhile::On("enabled"),
                enum_item(
                    "Period",
                    format!("{prefix}.period"),
                    crate::timing_units::LFO_PERIOD_OPTIONS.to_vec(),
                    crate::timing_units::LFO_PERIOD_OPTIONS
                        .iter()
                        .position(|period| *period == lfo.period)
                        .unwrap_or_else(|| {
                            crate::timing_units::note_unit_selection_index(&lfo.period)
                        }),
                ),
            ),
            shown_while(
                ShownWhile::On("enabled"),
                number_item(
                    "Depth",
                    format!("{prefix}.depthPct"),
                    i32::from(lfo.depth_pct),
                    0,
                    100,
                    1,
                ),
            ),
        ],
    )
}

pub(super) fn global_link_lfos_group(config: &NativeMenuConfig) -> NativeMenuItem {
    group(
        "LFOs",
        config
            .link_lfos
            .iter()
            .enumerate()
            .map(|(index, lfo)| {
                link_lfo_group(
                    format!("LFO{}", index + 1),
                    &format!("linkLfos.{index}"),
                    lfo,
                )
            })
            .collect(),
    )
}

/// When a change of the layer's speed or scan takes effect: the scan rows and Build's Step Rate.
pub(super) fn change_at_item(prefix: &str, sense: &NativeLinkLayer) -> NativeMenuItem {
    wire_enum_item(
        "Change At",
        format!("{prefix}.changeAt"),
        ChangeAt::ALL,
        ChangeAt::wire_name,
        sense.change_at,
    )
}

pub(super) fn scanning_group(prefix: &str, sense: &NativeLinkLayer) -> NativeMenuItem {
    let mut children = vec![wire_enum_item(
        "Scan Mode",
        format!("{prefix}.scanMode"),
        ScanMode::ALL,
        ScanMode::wire_name,
        sense.scan_mode,
    )];
    if sense.scan_mode == ScanMode::Scanning {
        children.extend(vec![
            wire_enum_item(
                "Scan Axis",
                format!("{prefix}.scanAxis"),
                ScanAxis::ALL,
                ScanAxis::wire_name,
                sense.scan_axis,
            ),
            enum_item(
                "Scan Unit",
                format!("{prefix}.scanUnit"),
                crate::timing_units::NOTE_UNIT_OPTIONS.to_vec(),
                crate::timing_units::note_unit_selection_index(&sense.scan_unit),
            ),
            wire_enum_item(
                "Scan Dir",
                format!("{prefix}.scanDirection"),
                ScanDirection::ALL,
                ScanDirection::wire_name,
                sense.scan_direction,
            ),
            enum_item(
                "Sections",
                format!("{prefix}.scanSections"),
                vec!["1", "2", "4", "8"],
                selected_index(&["1", "2", "4", "8"], &sense.scan_sections.to_string()),
            ),
        ]);
        if sense.scan_sections > 1 {
            children.push(wire_enum_item(
                "Mapping",
                format!("{prefix}.scanMapping"),
                ScanMapping::ALL,
                ScanMapping::wire_name,
                sense.scan_mapping,
            ));
        }
        children.push(wire_enum_item(
            "Lanes",
            format!("{prefix}.scanLanes"),
            ScanLanes::ALL,
            ScanLanes::wire_name,
            sense.scan_lanes,
        ));
    }
    group("Scanning", children)
}

pub(super) fn events_group(
    prefix: &str,
    sense: &NativeLinkLayer,
    instrument_options: &[String],
) -> NativeMenuItem {
    let mut children = vec![
        bool_item(
            "Note Preview",
            format!("{prefix}.notePreview"),
            sense.note_preview,
        ),
        enum_item_from_strings(
            "Live Inst",
            format!("{prefix}.liveInst"),
            instrument_options.to_vec(),
            slot_option_selected(sense.live_slot, instrument_options.len()),
        ),
    ];
    for (inst_label, label, key, event, slot) in [
        (
            "Tile On Inst",
            "Tile On",
            "activate",
            sense.activate,
            "activate.slot",
        ),
        (
            "Stays Inst",
            "Stays On",
            "stable",
            sense.stable,
            "stable.slot",
        ),
        (
            "Tile Off Inst",
            "Tile Off",
            "deactivate",
            sense.deactivate,
            "deactivate.slot",
        ),
    ] {
        children.push(enum_item_from_strings(
            inst_label,
            format!("{prefix}.mapping.{key}.slot"),
            instrument_options.to_vec(),
            slot_option_selected(event.slot, instrument_options.len()),
        ));
        children.push(shown_while(
            ShownWhile::PickedOther {
                field: slot,
                option: "none",
            },
            wire_enum_item(
                label,
                format!("{prefix}.mapping.{key}.action"),
                TriggerAction::ALL,
                TriggerAction::wire_name,
                event.action,
            ),
        ));
    }
    group("Events", children)
}

/// Trigger Prob. plays each tile's own probability, not all or none.
const BY_TILE: ShownWhile = ShownWhile::Picked {
    field: "triggerProbabilityMode",
    option: "custom",
};

pub(super) fn trigger_probability_group(
    index: usize,
    prefix: &str,
    sense: &NativeLinkLayer,
) -> NativeMenuItem {
    group(
        "Trigger Prob.",
        vec![
            wire_enum_item(
                "Mode",
                format!("{prefix}.triggerProbabilityMode"),
                TriggerProbabilityMode::ALL,
                TriggerProbabilityMode::wire_name,
                sense.trigger_probability_mode,
            ),
            shown_while(
                BY_TILE,
                number_item(
                    "Low Prob",
                    format!("{prefix}.triggerProbabilityLowPct"),
                    i32::from(sense.trigger_probability_low_pct),
                    0,
                    100,
                    1,
                ),
            ),
            shown_while(
                BY_TILE,
                number_item(
                    "High Prob",
                    format!("{prefix}.triggerProbabilityHighPct"),
                    i32::from(sense.trigger_probability_high_pct),
                    0,
                    100,
                    1,
                ),
            ),
            bool_item(
                "Always Note Off",
                format!("{prefix}.alwaysNoteOff"),
                sense.always_note_off,
            ),
            action_item(
                "Assign",
                format!("{prefix}.triggerProbability.map"),
                NativeMenuAction::PlatformEffect(PlatformAction::TriggerProbabilityAssign(index)),
            ),
        ],
    )
}
