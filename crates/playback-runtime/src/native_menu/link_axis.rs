use super::{bool_item, group, number_item, wire_enum_item, NativeMenuItem};
use crate::native_runner::{LaneCurve, NativeLinkAxis, NativeValueLane};

const GRID_OFFSET_LIMIT: i32 = 7;

pub(super) fn axis_group(prefix: &str, label: &str, axis: &NativeLinkAxis) -> NativeMenuItem {
    let mut pitch_children = vec![bool_item(
        "Enabled",
        format!("{prefix}.pitch.enabled"),
        axis.pitch_enabled,
    )];
    if axis.pitch_enabled {
        pitch_children.extend(vec![
            number_item(
                "Steps",
                format!("{prefix}.pitch.steps"),
                axis.pitch_steps,
                -16,
                16,
                1,
            ),
            bool_item(
                "Restart Section",
                format!("{prefix}.pitch.restartEachSection"),
                axis.pitch_restart_each_section,
            ),
        ]);
    }
    group(
        label,
        vec![
            group("Pitch Steps", pitch_children),
            lane_group("Velocity", &format!("{prefix}.velocity"), &axis.velocity),
            lane_group(
                "Filter Cutoff",
                &format!("{prefix}.filterCutoff"),
                &axis.filter_cutoff,
            ),
            lane_group(
                "Filter Res",
                &format!("{prefix}.filterResonance"),
                &axis.filter_resonance,
            ),
        ],
    )
}

fn lane_group(label: &str, prefix: &str, lane: &NativeValueLane) -> NativeMenuItem {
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
            number_item(
                "Grid Offs",
                format!("{prefix}.gridOffset"),
                lane.grid_offset,
                -GRID_OFFSET_LIMIT,
                GRID_OFFSET_LIMIT,
                1,
            ),
            wire_enum_item(
                "Curve",
                format!("{prefix}.curve"),
                LaneCurve::ALL,
                LaneCurve::wire_name,
                lane.curve,
            ),
        ]);
    }
    group(label, children)
}
