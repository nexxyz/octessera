use super::{bool_item, group, number_item, wire_enum_item, NativeMenuItem};
use crate::native_runner::{
    LaneCurve, NativeLinkAxis, NativeLinkIntensity, NativeValueLane, MAX_INTENSITY_AMOUNT_PCT,
};

const GRID_OFFSET_LIMIT: i32 = 7;

pub(super) fn axis_group(prefix: &str, label: &str, axis: &NativeLinkAxis) -> NativeMenuItem {
    group(
        label,
        vec![
            lane_group(
                "Velocity",
                &format!("{prefix}.velocity"),
                &axis.velocity,
                true,
            ),
            lane_group(
                "Filter Cutoff",
                &format!("{prefix}.filterCutoff"),
                &axis.filter_cutoff,
                true,
            ),
            lane_group(
                "Filter Res",
                &format!("{prefix}.filterResonance"),
                &axis.filter_resonance,
                true,
            ),
            lane_group("Bend", &format!("{prefix}.bend"), &axis.bend, true),
        ],
    )
}

/// A layer's Intensity group: Amount and Offset, then the lanes of the X/Y kinds, which have no
/// Grid Offs.
pub(super) fn intensity_group(prefix: &str, intensity: &NativeLinkIntensity) -> NativeMenuItem {
    group(
        "Intensity",
        vec![
            number_item(
                "Amount",
                format!("{prefix}.amountPct"),
                i32::from(intensity.amount_pct),
                0,
                i32::from(MAX_INTENSITY_AMOUNT_PCT),
                1,
            ),
            number_item(
                "Offset",
                format!("{prefix}.offset"),
                intensity.offset,
                -127,
                127,
                1,
            ),
            lane_group(
                "Velocity",
                &format!("{prefix}.velocity"),
                &intensity.velocity,
                false,
            ),
            lane_group(
                "Filter Cutoff",
                &format!("{prefix}.filterCutoff"),
                &intensity.filter_cutoff,
                false,
            ),
            lane_group(
                "Filter Res",
                &format!("{prefix}.filterResonance"),
                &intensity.filter_resonance,
                false,
            ),
            lane_group("Bend", &format!("{prefix}.bend"), &intensity.bend, false),
        ],
    )
}

fn lane_group(
    label: &str,
    prefix: &str,
    lane: &NativeValueLane,
    grid_offset: bool,
) -> NativeMenuItem {
    let mut children = vec![bool_item(
        "Enabled",
        format!("{prefix}.enabled"),
        lane.enabled,
    )];
    if lane.enabled {
        children.extend(vec![
            number_item(
                "From",
                format!("{prefix}.from"),
                i32::from(lane.from),
                0,
                127,
                1,
            ),
            number_item("To", format!("{prefix}.to"), i32::from(lane.to), 0, 127, 1),
        ]);
        if grid_offset {
            children.push(number_item(
                "Grid Offs",
                format!("{prefix}.gridOffset"),
                lane.grid_offset,
                -GRID_OFFSET_LIMIT,
                GRID_OFFSET_LIMIT,
                1,
            ));
        }
        children.push(wire_enum_item(
            "Curve",
            format!("{prefix}.curve"),
            LaneCurve::ALL,
            LaneCurve::wire_name,
            lane.curve,
        ));
    }
    group(label, children)
}
